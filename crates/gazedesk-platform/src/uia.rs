use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gazedesk_core::safety::SafetyController;
use gazedesk_core::traits::{ElementProvider, ElementQueryResult};
use gazedesk_core::types::{ClickTarget, RectI32, TargetControlType};

const UIA_QUERY_BUDGET_MS: u64 = 120;
const UIA_INTERNAL_WALK_BUDGET_MS: u64 = 100;
const UIA_CACHE_TTL_MS: u64 = 200;
const UIA_CACHE_SPATIAL_SLACK_PX: i32 = 24;
const UIA_MAX_DEPTH: usize = 8;
const UIA_MAX_NODES: usize = 1500;

#[derive(Debug, Clone)]
struct CachedQuery {
    x: i32,
    y: i32,
    radius_px: i32,
    at: Instant,
    result: ElementQueryResult,
}

struct UiaRequest {
    x: i32,
    y: i32,
    radius_px: i32,
    reply: mpsc::SyncSender<ElementQueryResult>,
}

#[derive(Debug)]
pub struct WinElementProvider {
    tx: Option<mpsc::SyncSender<UiaRequest>>,
    join: Option<JoinHandle<()>>,
    cache: Option<CachedQuery>,
}

impl Default for WinElementProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl WinElementProvider {
    #[must_use]
    pub fn new() -> Self {
        #[cfg(windows)]
        {
            win_impl::spawn_uia_worker()
        }
        #[cfg(not(windows))]
        {
            Self {
                tx: None,
                join: None,
                cache: None,
            }
        }
    }
}

impl Drop for WinElementProvider {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl ElementProvider for WinElementProvider {
    fn elements_near(&mut self, x: i32, y: i32, radius_px: i32) -> ElementQueryResult {
        let radius_px = radius_px.max(1);
        if let Some(cached) = &self.cache {
            if cached.at.elapsed() < Duration::from_millis(UIA_CACHE_TTL_MS)
                && cached.radius_px == radius_px
                && (x - cached.x).abs() <= UIA_CACHE_SPATIAL_SLACK_PX
                && (y - cached.y).abs() <= UIA_CACHE_SPATIAL_SLACK_PX
            {
                return cached.result.clone();
            }
        }

        let Some(tx) = &self.tx else {
            return ElementQueryResult::default();
        };

        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        let req = UiaRequest {
            x,
            y,
            radius_px,
            reply: reply_tx,
        };
        if tx.try_send(req).is_err() {
            return self
                .cache
                .as_ref()
                .map(|c| c.result.clone())
                .unwrap_or_default();
        }

        match reply_rx.recv_timeout(Duration::from_millis(UIA_QUERY_BUDGET_MS)) {
            Ok(result) => {
                self.cache = Some(CachedQuery {
                    x,
                    y,
                    radius_px,
                    at: Instant::now(),
                    result: result.clone(),
                });
                result
            }
            Err(_) => {
                tracing::debug!("UIA query exceeded {} ms budget", UIA_QUERY_BUDGET_MS);
                ElementQueryResult::default()
            }
        }
    }
}

#[must_use]
pub fn classify_risky_label(name: &str) -> bool {
    SafetyController::is_risky_name(name)
}

#[cfg(windows)]
mod win_impl {
    use std::collections::VecDeque;

    use windows::Win32::Foundation::POINT;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTreeWalker,
        UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId,
        UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_HyperlinkControlTypeId,
        UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId, UIA_RadioButtonControlTypeId,
        UIA_SplitButtonControlTypeId, UIA_TabItemControlTypeId, UIA_TreeItemControlTypeId,
        UIA_WindowControlTypeId,
    };

    use super::*;

    fn map_control_type(ct: i32) -> Option<TargetControlType> {
        if ct == UIA_ButtonControlTypeId.0 {
            Some(TargetControlType::Button)
        } else if ct == UIA_HyperlinkControlTypeId.0 {
            Some(TargetControlType::Hyperlink)
        } else if ct == UIA_MenuItemControlTypeId.0 {
            Some(TargetControlType::MenuItem)
        } else if ct == UIA_CheckBoxControlTypeId.0 {
            Some(TargetControlType::CheckBox)
        } else if ct == UIA_RadioButtonControlTypeId.0 {
            Some(TargetControlType::RadioButton)
        } else if ct == UIA_TabItemControlTypeId.0 {
            Some(TargetControlType::TabItem)
        } else if ct == UIA_ListItemControlTypeId.0 {
            Some(TargetControlType::ListItem)
        } else if ct == UIA_TreeItemControlTypeId.0 {
            Some(TargetControlType::TreeItem)
        } else if ct == UIA_ComboBoxControlTypeId.0 {
            Some(TargetControlType::ComboBox)
        } else if ct == UIA_EditControlTypeId.0 {
            Some(TargetControlType::Edit)
        } else if ct == UIA_SplitButtonControlTypeId.0 {
            Some(TargetControlType::SplitButton)
        } else {
            None
        }
    }

    fn is_browser_class_name(cls: &str) -> bool {
        let lower = cls.to_ascii_lowercase();
        lower.contains("chrome_widgetwin")
            || lower.contains("chrome_renderwidgethosthwnd")
            || lower.contains("mozillawindowclass")
            || lower.contains("edge")
    }

    fn rect_distance_sq(rect: RectI32, px: i32, py: i32) -> i64 {
        let nx = px.clamp(rect.x, rect.x.saturating_add(rect.width));
        let ny = py.clamp(rect.y, rect.y.saturating_add(rect.height));
        let dx = i64::from(nx - px);
        let dy = i64::from(ny - py);
        dx * dx + dy * dy
    }

    fn rect_might_overlap_search(rect: RectI32, px: i32, py: i32, margin: i32) -> bool {
        if rect.width <= 0 || rect.height <= 0 {
            return true;
        }
        let min_x = px.saturating_sub(margin);
        let max_x = px.saturating_add(margin);
        let min_y = py.saturating_sub(margin);
        let max_y = py.saturating_add(margin);
        let rx2 = rect.x.saturating_add(rect.width);
        let ry2 = rect.y.saturating_add(rect.height);
        rx2 >= min_x && rect.x <= max_x && ry2 >= min_y && rect.y <= max_y
    }

    fn query_uia(
        automation: &IUIAutomation,
        walker: &IUIAutomationTreeWalker,
        x: i32,
        y: i32,
        radius_px: i32,
    ) -> ElementQueryResult {
        let started = Instant::now();
        let budget = Duration::from_millis(UIA_INTERNAL_WALK_BUDGET_MS);

        // SAFETY: STA COM UIA call with valid POINT.
        let Ok(point_el) = (unsafe { automation.ElementFromPoint(POINT { x, y }) }) else {
            return ElementQueryResult::default();
        };

        let mut is_browser_viewport = false;
        let mut root = point_el.clone();
        for _ in 0..5 {
            if started.elapsed() >= budget {
                break;
            }
            // SAFETY: Read-only COM property queries on valid UIA element.
            unsafe {
                if let Ok(ct) = root.CurrentControlType() {
                    if ct == UIA_DocumentControlTypeId {
                        is_browser_viewport = true;
                    }
                    if ct == UIA_WindowControlTypeId {
                        if let Ok(cls) = root.CurrentClassName() {
                            if is_browser_class_name(&cls.to_string()) {
                                is_browser_viewport = true;
                            }
                        }
                        break;
                    }
                }
                if let Ok(cls) = root.CurrentClassName() {
                    if is_browser_class_name(&cls.to_string()) {
                        is_browser_viewport = true;
                    }
                }
            }
            // SAFETY: Walks up control tree to enclosing container/window.
            match unsafe { walker.GetParentElement(&root) } {
                Ok(parent) => {
                    root = parent;
                }
                Err(_) => break,
            }
        }

        let r2 = i64::from(radius_px) * i64::from(radius_px);
        let prune_margin = radius_px.saturating_add(240);
        let mut targets = Vec::new();
        let mut queue: VecDeque<(IUIAutomationElement, usize)> = VecDeque::new();
        queue.push_back((root, 0));
        let mut visited: usize = 0;

        while let Some((el, depth)) = queue.pop_front() {
            if visited >= UIA_MAX_NODES || started.elapsed() >= budget {
                break;
            }
            visited += 1;

            // SAFETY: UIA property reads on live COM element on owning STA thread.
            let (ct, rect, offscreen, enabled) = unsafe {
                let ct = el.CurrentControlType().map(|v| v.0).unwrap_or(0);
                let rc = el.CurrentBoundingRectangle().ok().map(|r| RectI32 {
                    x: r.left,
                    y: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                });
                let offscreen = el
                    .CurrentIsOffscreen()
                    .map(|b| b.as_bool())
                    .unwrap_or(false);
                let enabled = el.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(true);
                (ct, rc, offscreen, enabled)
            };

            if ct == UIA_DocumentControlTypeId.0 {
                is_browser_viewport = true;
            }

            if let Some(rc) = rect {
                if depth > 0 && !rect_might_overlap_search(rc, x, y, prune_margin) {
                    continue;
                }
                if !offscreen
                    && enabled
                    && rc.width >= 4
                    && rc.height >= 4
                    && rc.width <= 1600
                    && rc.height <= 1200
                    && rect_distance_sq(rc, x, y) <= r2
                {
                    if let Some(control_type) = map_control_type(ct) {
                        // SAFETY: Read-only string property access on STA UIA element.
                        let (name, auto_id) = unsafe {
                            let n = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                            let id = el
                                .CurrentAutomationId()
                                .map(|b| b.to_string())
                                .unwrap_or_default();
                            (n, id)
                        };
                        let id = if auto_id.is_empty() {
                            format!("uia_{}_{}_{}", rc.x, rc.y, targets.len())
                        } else {
                            auto_id
                        };
                        let is_risky = classify_risky_label(&name);
                        targets.push(ClickTarget {
                            id,
                            name,
                            control_type,
                            rect: rc,
                            is_risky,
                        });
                    }
                }
            }

            if depth < UIA_MAX_DEPTH {
                // SAFETY: TreeWalker child/sibling iteration on owning STA thread.
                if let Ok(mut child) = unsafe { walker.GetFirstChildElement(&el) } {
                    let mut child_count = 0usize;
                    while child_count < 128 && visited + queue.len() < UIA_MAX_NODES {
                        queue.push_back((child.clone(), depth + 1));
                        child_count += 1;
                        match unsafe { walker.GetNextSiblingElement(&child) } {
                            Ok(next) => child = next,
                            Err(_) => break,
                        }
                    }
                }
            }
        }

        let browser_a11y_empty = is_browser_viewport && targets.is_empty();
        ElementQueryResult {
            targets,
            browser_a11y_empty,
        }
    }

    pub fn spawn_uia_worker() -> WinElementProvider {
        let (tx, rx) = mpsc::sync_channel::<UiaRequest>(1);
        let join = std::thread::Builder::new()
            .name("gazedesk-uia-sta".to_owned())
            .spawn(move || {
                // SAFETY: Initializes COM as STA on this dedicated UIA worker thread.
                let co_init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                if co_init.is_err() {
                    tracing::warn!(?co_init, "CoInitializeEx failed in UIA thread");
                    return;
                }

                // SAFETY: Instantiates CUIAutomation in-proc COM object on STA thread.
                let automation: Result<IUIAutomation, _> =
                    unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) };
                let Ok(automation) = automation else {
                    tracing::warn!("CoCreateInstance(CUIAutomation) failed");
                    unsafe { CoUninitialize() };
                    return;
                };

                // SAFETY: Acquires standard ControlViewWalker.
                let Ok(walker) = (unsafe { automation.ControlViewWalker() }) else {
                    tracing::warn!("IUIAutomation::ControlViewWalker failed");
                    unsafe { CoUninitialize() };
                    return;
                };

                while let Ok(req) = rx.recv() {
                    let result = query_uia(&automation, &walker, req.x, req.y, req.radius_px);
                    let _ = req.reply.try_send(result);
                }

                drop(walker);
                drop(automation);
                // SAFETY: Balances CoInitializeEx on this thread.
                unsafe { CoUninitialize() };
            })
            .ok();

        WinElementProvider {
            tx: Some(tx),
            join,
            cache: None,
        }
    }
}

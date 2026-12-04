import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import '../shared.css';
import { OverlayApp } from './App';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <OverlayApp />
  </StrictMode>,
);

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import '../shared.css';
import { VisionApp } from './App';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <VisionApp />
  </StrictMode>,
);

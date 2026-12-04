import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import '../shared.css';
import { MagnifierApp } from './App';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <MagnifierApp />
  </StrictMode>,
);

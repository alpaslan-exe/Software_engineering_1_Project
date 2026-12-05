/** @author Yaseen (P3) */
import '@testing-library/jest-dom/vitest';
import { afterEach } from 'vitest';
import { cleanup } from '@testing-library/react';

// Testing Library only auto-cleans when test globals exist; unmount after each test explicitly.
afterEach(() => {
  cleanup();
});

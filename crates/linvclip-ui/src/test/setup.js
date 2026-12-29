import "@testing-library/jest-dom/vitest";
import { afterEach, vi } from "vitest";
import { cleanup } from "@testing-library/react";

// Node 25+ ships its own `localStorage` global, which is `undefined` unless
// the process was started with --localstorage-file, and it shadows the one
// jsdom provides. Point the globals back at jsdom's storage.
for (const name of ["localStorage", "sessionStorage"]) {
    if (!globalThis[name] && globalThis.jsdom?.window?.[name]) {
        Object.defineProperty(globalThis, name, {
            value: globalThis.jsdom.window[name],
            configurable: true,
            writable: true,
        });
    }
}

// Tauri APIs are not available under jsdom; tests that exercise them mock
// `invoke` explicitly, but default no-ops keep imports from throwing.
vi.mock("@tauri-apps/api/core", () => ({
    invoke: vi.fn(() => Promise.resolve(undefined)),
}));
vi.mock("@tauri-apps/api/event", () => ({
    listen: vi.fn(() => Promise.resolve(() => {})),
}));
vi.mock("@tauri-apps/api/window", () => ({
    getCurrentWindow: vi.fn(() => ({
        hide: vi.fn(() => Promise.resolve()),
        setSize: vi.fn(() => Promise.resolve()),
    })),
}));
vi.mock("@tauri-apps/plugin-shell", () => ({
    open: vi.fn(() => Promise.resolve()),
}));

afterEach(() => {
    cleanup();
    localStorage.clear();
});

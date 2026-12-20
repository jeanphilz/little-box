import { beforeEach, describe, expect, it, vi } from "vitest";

const { invokeMock, getKeyListener, setKeyListener } = vi.hoisted(() => {
  let listener:
    | ((event: { payload: { key: number; pressed: boolean; time: number } }) => void)
    | null = null;
  return {
    invokeMock: vi.fn(),
    getKeyListener: () => listener,
    setKeyListener: (cb: typeof listener) => {
      listener = cb;
    },
  };
});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((_name: string, cb: Parameters<typeof setKeyListener>[0]) => {
    setKeyListener(cb);
    return Promise.resolve(() => {});
  }),
}));

import { startCapture, stopCapture } from "./capture";
import { state } from "./state";

describe("capture", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockResolvedValue(undefined);
    state.platform = { os: "linux", wayland: false, command: "little-box" };
  });

  it("captures DOM key events on Linux, ignores AltGraph and repeat, and cleans up", async () => {
    const received: { key: number; pressed: boolean }[] = [];
    await startCapture((event) => {
      received.push({ key: event.key, pressed: event.pressed });
    });

    expect(invokeMock).not.toHaveBeenCalled();

    window.dispatchEvent(new KeyboardEvent("keydown", { code: "KeyA", key: "a" }));
    window.dispatchEvent(new KeyboardEvent("keydown", { code: "KeyA", key: "a", repeat: true }));
    window.dispatchEvent(new KeyboardEvent("keydown", { code: "AltRight", key: "AltGraph" }));
    window.dispatchEvent(new KeyboardEvent("keyup", { code: "KeyA", key: "a" }));

    expect(received).toEqual([
      { key: 0x1e, pressed: true },
      { key: 0x1e, pressed: false },
    ]);

    await stopCapture();
    expect(invokeMock).toHaveBeenCalledWith("set_key_capture", { active: false });

    window.dispatchEvent(new KeyboardEvent("keydown", { code: "KeyB", key: "b" }));
    expect(received).toHaveLength(2);
  });

  it("delegates capture to backend hook on Windows and forwards Tauri key events", async () => {
    state.platform.os = "windows";
    const received: { key: number; pressed: boolean; time: number }[] = [];
    await startCapture((event) => received.push(event));

    expect(invokeMock).toHaveBeenCalledWith("set_key_capture", { active: true });
    getKeyListener()?.({ payload: { key: 0x1e, pressed: true, time: 123 } });
    expect(received).toEqual([{ key: 0x1e, pressed: true, time: 123 }]);

    await stopCapture();
    expect(invokeMock).toHaveBeenCalledWith("set_key_capture", { active: false });
  });

  it("delegates capture to backend hook on Linux when keyboardEngine is available", async () => {
    state.platform = { os: "linux", wayland: true, keyboardEngine: true, command: "little-box" };
    const received: { key: number; pressed: boolean; time: number }[] = [];
    await startCapture((event) => received.push(event));

    expect(invokeMock).toHaveBeenCalledWith("set_key_capture", { active: true });
    getKeyListener()?.({ payload: { key: 0x15b, pressed: true, time: 456 } });
    expect(received).toEqual([{ key: 0x15b, pressed: true, time: 456 }]);

    await stopCapture();
    expect(invokeMock).toHaveBeenCalledWith("set_key_capture", { active: false });
  });
});

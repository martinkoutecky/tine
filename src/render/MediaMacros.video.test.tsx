import { afterEach, describe, expect, it, vi } from "vitest";
import { createSignal } from "solid-js";
import { render } from "solid-js/web";

const viewerMode = { quickShare: false };
vi.mock("../interface/publishedFlags", async (orig) => {
  const actual = await orig<typeof import("../interface/publishedFlags")>();
  return { ...actual, isQuickShareViewer: () => viewerMode.quickShare };
});

import { VideoMacro } from "./MediaMacros";

afterEach(() => {
  viewerMode.quickShare = false;
  document.body.innerHTML = "";
});

describe("VideoMacro live provider transitions and Quick Share Viewer", () => {
  it("switches iframe src, id, allow and referrerpolicy in place across providers and fallbacks", () => {
    const [body, setBody] = createSignal("video https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42");
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <VideoMacro body={body()} />, root);
    try {
      let iframe = root.querySelector("iframe")!;
      expect(iframe.src).toBe("https://www.youtube.com/embed/dQw4w9WgXcQ?enablejsapi=1");
      expect(iframe.id).toMatch(/^youtube-player-/);
      expect(iframe.getAttribute("referrerpolicy")).toBe("strict-origin-when-cross-origin");
      expect(iframe.getAttribute("allow")).toContain("picture-in-picture");

      setBody("video https://vimeo.com/76979871");
      iframe = root.querySelector("iframe")!;
      expect(iframe.src).toBe("https://player.vimeo.com/video/76979871");
      expect(iframe.getAttribute("id")).toBeNull();
      expect(iframe.getAttribute("referrerpolicy")).toBeNull();
      expect(iframe.getAttribute("allow")).toBe("accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope");

      setBody("video https://BILIBILI.com/video/bvAb");
      iframe = root.querySelector("iframe")!;
      expect(iframe.src).toBe("https://player.bilibili.com/player.html?bvid=bvAb&high_quality=1");
      expect(iframe.getAttribute("id")).toBeNull();
      expect(iframe.getAttribute("allow")).toBeNull();
      expect(iframe.getAttribute("referrerpolicy")).toBeNull();

      setBody("video https://example.org/clip.mp4");
      expect(root.querySelector("iframe")).toBeNull();
      expect(root.querySelector("video")?.getAttribute("src")).toBe("https://example.org/clip.mp4");

      setBody("video https://loom.com/share/abc123");
      expect(root.querySelector("video")).toBeNull();
      expect(root.querySelector("a")?.getAttribute("href")).toBe("https://loom.com/share/abc123");

      setBody("video javascript:youtu.be/dQw4w9WgXcQ");
      expect(root.querySelector("a")).toBeNull();
      expect(root.textContent).toBe("javascript:youtu.be/dQw4w9WgXcQ");
    } finally {
      dispose();
    }
  });

  it.each([
    ["https://h.example/a.mov", true], ["https://h.example/a.m4v", true], ["https://h.example/a.mp4#t=10", true],
    ["https://h.example/a.mp4?x=1#t=10", true], ["https://h.example/A.MP4", true], ["https://h.example/a.ogg", true],
    ["https://h.example/a.mp3", true], ["https://h.example/dl?name=clip.mp4", true], ["https://h.example/dl?name=clip.mp4?t=10", true],
    ["https://h.example/watch", false], ["https://h.example/a.png", false], ["https://h.example/a.mp4/info", false], ["https://clip.mov", false],
  ])("{{video %s}} plays: %s, at the address as written", (url, plays) => {
    const root = document.createElement("div");
    const dispose = render(() => <VideoMacro body={`video ${url}`} />, root);
    try {
      expect(root.querySelector("video")?.getAttribute("src") ?? null).toBe(plays ? url : null);
      expect(root.querySelector("a")?.getAttribute("href") ?? null).toBe(plays ? null : url);
    } finally { dispose(); }
  });

  it("a player that cannot play becomes the link again, and another address is tried anew", () => {
    const [body, setBody] = createSignal("video https://h.example/a.avi");
    const root = document.createElement("div");
    const dispose = render(() => <VideoMacro body={body()} />, root);
    try {
      root.querySelector("video")!.dispatchEvent(new Event("error"));
      expect(root.querySelector("video")).toBeNull();
      expect(root.querySelector("a")?.getAttribute("href")).toBe("https://h.example/a.avi");
      setBody("video https://h.example/b.mp4");
      expect(root.querySelector("video")?.getAttribute("src")).toBe("https://h.example/b.mp4");
    } finally { dispose(); }
  });

  it("Quick Share Viewer short-circuits safeUrl -> embed.src -> url without mounting resources", () => {
    viewerMode.quickShare = true;
    const cases: Array<[string, string | null]> = [
      ["video https://youtu.be/dQw4w9WgXcQ", "https://youtu.be/dQw4w9WgXcQ"],
      ["youtube dQw4w9WgXcQ", "https://www.youtube.com/embed/dQw4w9WgXcQ?enablejsapi=1"],
      ["vimeo 76979871", "https://player.vimeo.com/video/76979871"],
      ["bilibili BV1xx411c7mD", "https://player.bilibili.com/player.html?bvid=BV1xx411c7mD&high_quality=1"],
      ["video dQw4w9WgXcQ", null],
      ["bilibili bvAb", null],
    ];
    for (const [body, expectedHref] of cases) {
      const root = document.createElement("div");
      document.body.append(root);
      const dispose = render(() => <VideoMacro body={body} />, root);
      try {
        expect(root.querySelector("iframe,video,audio,img")).toBeNull();
        expect(root.querySelector("a")?.getAttribute("href") ?? null).toBe(expectedHref);
      } finally {
        dispose();
        root.remove();
      }
    }
  });
});

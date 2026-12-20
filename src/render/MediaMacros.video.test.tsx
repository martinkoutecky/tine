import { afterEach, describe, expect, it, vi } from "vitest";
import { createSignal } from "solid-js";
import { render } from "solid-js/web";

const viewerMode = { quickShare: false };
vi.mock("../interface/publishedBackend", async (orig) => {
  const actual = await orig<typeof import("../interface/publishedBackend")>();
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

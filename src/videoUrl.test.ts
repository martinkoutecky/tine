import { describe, expect, it } from "vitest";
import { videoFrame, videoInsertion } from "./videoUrl";
import { mediaHttpUrl } from "./names";

describe("videoInsertion", () => {
  it("wraps recognized YouTube, Vimeo, Bilibili and Loom URLs unchanged", () => {
    const accepted = [
      "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42",
      "https://m.youtube.com/watch?v=dQw4w9WgXcQ",
      "https://youtube.com/embed/dQw4w9WgXcQ?start=7",
      "http://youtu.be/dQw4w9WgXcQ?t=3",
      "https://y2u.be/dQw4w9WgXcQ",
      "https://youtube-nocookie.com/embed/dQw4w9WgXcQ",
      "https://vimeo.com/76979871",
      "https://player.vimeo.com/video/76979871",
      "https://www.bilibili.com/video/BV1xx411c7mD?p=3",
      "https://loom.com/share/abc123",
      "https://www.loom.com/embed/abc123",
      "//youtu.be/dQw4w9WgXcQ",
      "vimeo.com/123",
    ];
    for (const raw of accepted) {
      expect(videoInsertion(raw)).toBe(`{{video ${raw}}}`);
    }
  });

  it("rejects non-video URLs, whitespace, bare ids and invalid Loom paths", () => {
    const rejected = [
      "",
      "https://youtu.be/",
      "https://loom.com/abc",
      "https://BILIBILI.com/video/bvAb",
      "https://example.org/a.mp4",
      " https://vimeo.com/123 ",
      "https://youtu.be/a b",
      "dQw4w9WgXcQ",
      "76979871",
      "BV1xx411c7mD",
    ];
    for (const raw of rejected) {
      expect(videoInsertion(raw)).toBeNull();
    }
  });
});

describe("videoFrame", () => {
  it("classifies admitted URLs in YouTube, Vimeo, Bilibili order and calls admit once", () => {
    let calls = 0;
    const admit = (url: string) => {
      calls++;
      return mediaHttpUrl(url);
    };

    expect(videoFrame({ name: "video", arg: "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42" }, admit)).toEqual({
      kind: "youtube",
      src: "https://www.youtube.com/embed/dQw4w9WgXcQ?enablejsapi=1",
    });
    expect(calls).toBe(1);

    calls = 0;
    expect(videoFrame({ name: "video", arg: "https://vimeo.com/123abc" }, admit)).toEqual({
      kind: "vimeo",
      src: "https://player.vimeo.com/video/123",
    });
    expect(calls).toBe(1);

    calls = 0;
    expect(videoFrame({ name: "video", arg: "https://BILIBILI.com/video/bvAb" }, admit)).toEqual({
      kind: "bilibili",
      src: "https://player.bilibili.com/player.html?bvid=bvAb&high_quality=1",
    });
    expect(calls).toBe(1);

    calls = 0;
    expect(videoFrame({ name: "youtube", arg: "https://vimeo.com/76979871" }, admit)).toEqual({
      kind: "vimeo",
      src: "https://player.vimeo.com/video/76979871",
    });
    expect(calls).toBe(1);

    calls = 0;
    expect(videoFrame({ name: "video", arg: "https://loom.com/share/abc123" }, admit)).toBeNull();
    expect(calls).toBe(1);
  });

  it("matches bare ids only for the matching provider name without URL flags", () => {
    expect(videoFrame({ name: "youtube", arg: "dQw4w9WgXcQ" }, mediaHttpUrl)).toEqual({
      kind: "youtube",
      src: "https://www.youtube.com/embed/dQw4w9WgXcQ?enablejsapi=1",
    });
    expect(videoFrame({ name: "video", arg: "dQw4w9WgXcQ" }, mediaHttpUrl)).toBeNull();
    expect(videoFrame({ name: "vimeo", arg: "76979871" }, mediaHttpUrl)).toEqual({
      kind: "vimeo",
      src: "https://player.vimeo.com/video/76979871",
    });
    expect(videoFrame({ name: "bilibili", arg: "BV1xx411c7mD" }, mediaHttpUrl)).toEqual({
      kind: "bilibili",
      src: "https://player.bilibili.com/player.html?bvid=BV1xx411c7mD&high_quality=1",
    });
    expect(videoFrame({ name: "bilibili", arg: "bvAb" }, mediaHttpUrl)).toBeNull();
    expect(videoFrame({ name: "video", arg: "javascript:youtu.be/dQw4w9WgXcQ" }, mediaHttpUrl)).toBeNull();
  });
});

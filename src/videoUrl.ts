// OG 6e7afa8eb src/main/frontend/util/text.cljs:12-23.
const VIDEO_PROVIDER_RE = [
  /^((?:https?:)?\/\/)?((?:www).)?((?:bilibili.com))(\/(?:video\/)?)([\w-]+)(\?p=(\d+))?(\S+)?$/,
  /^((?:https?:)?\/\/)?((?:www).)?((?:loom.com))(\/(?:share\/|embed\/))([\w-]+)(\S+)?$/,
  /^((?:https?:)?\/\/)?((?:www).)?((?:player.vimeo.com|vimeo.com))(\/(?:video\/)?)([\w-]+)(\S+)?$/,
  /^((?:https?:)?\/\/)?((?:www|m).)?((?:youtube.com|youtu.be|y2u.be|youtube-nocookie.com))(\/(?:[\w-]+\?v=|embed\/|v\/)?)([\w-]+)([\S^?]+)?$/,
];

export function embeddableVideoMacro(url: string): string | null {
  return !!url && VIDEO_PROVIDER_RE.some((pattern) => pattern.test(url)) ? `{{video ${url}}}` : null;
}

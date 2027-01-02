// Every setting there is (17, H1): the screen is drawn from `settings`, and a new one is a line there, with its words in
// words/en/settings.txt. Where it lives follows from what it wishes for: in the graph's own file, and so it goes along to other
// devices and to Logseq; or on this device.
import type { Device, DeviceSetting, PageName, Setting, Settings, Style, Theme } from "../../channel";
import { type Key, type Plain, say, sayNumber } from "../../speech";
import { dayTitle, propertyName, said as saidName } from "../../surface";
import { plusDays, said, today } from "../days";
import type { Frame } from "../frame";
import { arrangesIt } from "../today";
import { seesMinimized } from "./tray";

/** `setting.NAME` is what it is called, `setting.NAME.about` what it does. */
export type SettingName = Key extends infer K ? (K extends `setting.${infer Name}.about` ? Name : never) : never;

/** What is in force. */
export interface InForce {
  readonly graph: Settings;
  readonly device: Device;
}
export type Wanted = { readonly graph: Setting } | { readonly device: DeviceSetting };
type Is<V> = (now: InForce) => V;

export interface Choice {
  /** Its sentence, or what makes its name. */
  readonly words: Plain | (() => string);
  readonly is: Is<boolean>;
  readonly wanted: Wanted;
}
/** What is wrong in what was typed, if anything; `isWhole`: nothing more is being typed. */
export type Wrong = (text: string, isWhole: boolean) => string | undefined;
export type Control =
  /** All in sight, or with `other` a list that opens: for more than three, or long ones. `other` names what is in force and none of them. */
  | { readonly choices: readonly Choice[]; readonly other?: Is<string> }
  | { readonly isOn: Is<boolean>; readonly to: (on: boolean) => Wanted }
  | { readonly text: Is<string>; readonly to: (text: string) => Wanted; readonly wrong: Wrong }
  | { readonly page: Is<PageName | null>; readonly to: (page: PageName | null) => Wanted }
  | FontControl
  | { readonly template: Is<string | null>; readonly to: (template: string | null) => Wanted };
/** What puts a line back as it is before anybody chooses; null: it is so. */
export function putsBack(line: Line, now: InForce, usual: Device["dress"]): Wanted | null {
  const then: InForce = { ...now, device: { ...now.device, dress: usual } };
  if ("choices" in line) return line.choices.find(({ is }) => is(then) && !is(now))?.wanted ?? null;
  return "isOn" in line && line.isOn(then) !== line.isOn(now) ? line.to(line.isOn(then)) : null;
}

/** One of the fonts of this device; `isFixed`: with letters that are all as wide. Null: as the style has it. */
export interface FontControl {
  readonly font: Is<string | null>;
  readonly isFixed: boolean;
  readonly to: (font: string | null) => Wanted;
}
export type Line = Control & {
  readonly category: Category;
  readonly name: SettingName;
  readonly lives: "graph" | "device";
  /** The part of its page, by the head of it: `SELDOM` is folded away. */
  readonly under: Under | undefined;
  /** Else it is not there: what it is about isn't either. */
  readonly when?: Is<boolean>;
  /** While something else decides: this sentence, in the place of what it does. */
  readonly overruled?: Is<Plain | null>;
  /** The page that says it instead, if there is one: then this line does nothing, and leads there. */
  readonly saidBy?: (frame: Frame, place: AbortSignal) => Promise<PageName | undefined>;
};

export const SELDOM = "settings.seldom", SEARCH = "settings.ofSearch", FONTS = "settings.ofFonts", SMALL = "settings.ofSmall";
export type Under = typeof SELDOM | typeof SEARCH | typeof FONTS | typeof SMALL;

const lives = (wanted: Wanted): Line["lives"] => ("graph" in wanted ? "graph" : "device");

function choice<V>(category: Category, name: SettingName, from: readonly (readonly [V, Choice["words"]])[], is: Is<V>, to: (value: V) => Wanted, under?: Under): Line {
  const choices = from.map(([value, words]) => ({ words, is: (now: InForce) => is(now) === value, wanted: to(value) }));
  return { category, name, lives: lives(choices[0]!.wanted), choices, under };
}
/** A list that opens. */
const listed = <V>(category: Category, name: SettingName, from: readonly (readonly [V, Choice["words"]])[], is: Is<V>, to: (value: V) => Wanted, other: (value: V) => string = String): Line => ({
  ...choice(category, name, from, is, to),
  other: (now) => other(is(now)),
});
const onOff = (category: Category, name: SettingName, isOn: Is<boolean>, to: (on: boolean) => Wanted, under?: Under): Line => ({ category, name, lives: lives(to(true)), isOn, to, under });
const aPage = (category: Category, name: SettingName, page: Is<PageName | null>, to: (page: PageName | null) => Wanted, under?: Under): Line => ({ category, name, lives: lives(to(null)), page, to, under });
const aTemplate = (category: Category, name: SettingName, template: Is<string | null>, to: (template: string | null) => Wanted, under?: Under): Line => ({ category, name, lives: lives(to(null)), template, to, under });

const aFont = (name: SettingName, isFixed: boolean, font: Is<string | null>, to: (font: string | null) => Wanted): Line => ({ category: "themes", name, lives: "device", font, isFixed, to, under: FONTS });
const aText = (category: Category, name: SettingName, text: Is<string>, to: (text: string) => Wanted, wrong: Wrong = () => undefined, under?: Under): Line => ({ category, name, lives: lives(to("")), text, to, wrong, under });

/** The first sign of a file's name that stands for nothing. While one still writes, `<da` may become one. */
const inFileName: Wrong = (text, isWhole) => {
  const sign = text.replace(/<(name|date|time)>/g, "/").match(isWhole ? /<[^<>/]*>?|>/ : /<[^<>/]*>/)?.[0];
  return sign && say("settings.unknownSign", { sign });
};
// the names go into the file as keywords, as Logseq reads them: these take no other signs
const inQuiet: Wrong = (text) => {
  const sign = text.match(/[^\p{L}\p{N}\s,，_./?!*+-]/u)?.[0];
  return sign && say("settings.noNameSign", { sign });
};

const looks = [["AsTheSystem", "setting.look.AsTheSystem"], ["Light", "setting.look.Light"], ["Dark", "setting.look.Dark"]] as const;
const sizes = [50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180, 190, 200, 220, 240, 260, 280, 300].map((n) => [n, () => `${sayNumber(n)}%`] as const);
const themes: readonly (readonly [Theme, Choice["words"]])[] = (["Tine", "Nord", "Solarized", "Gruvbox", "Soft"] as const).map((name) => [name, `setting.colours.${name}`]);
/** Hues, in degrees: how light they are follows from the theme, so each can be read. */
const accents = [
  [null, "setting.accent.theme"], [255, "setting.accent.blue"], [195, "setting.accent.teal"], [145, "setting.accent.green"], [95, "setting.accent.yellow"],
  [60, "setting.accent.orange"], [25, "setting.accent.red"], [355, "setting.accent.pink"], [300, "setting.accent.purple"],
] as const;
const styles = [[null, "setting.accent.theme"], ["Tine", "setting.style.Tine"], ["Book", "setting.style.Book"], ["Dense", "setting.style.Dense"]] as const;
const pixels = (width: number) => [width, () => say("setting.width.pixels", { n: width })] as const;
const widths = [560, 640, 714, 800, 900, 1000].map(pixels);
const wideWidths: readonly (readonly [number | null, Choice["words"]])[] = [[null, "setting.wideWidth.all"], ...[900, 1000, 1200, 1400, 1700].map(pixels)];
const threads = [["No", "setting.thread.No"], ["Path", "setting.thread.Path"], ["Branches", "setting.thread.Branches"]] as const;
const threadColours = [["Accent", "setting.threadColour.Accent"], ["Guides", "setting.threadColour.Guides"], ["Quiet", "setting.threadColour.Quiet"]] as const;
const webLinks = [["Underlined", "setting.webLinks.Underlined"], ["Dotted", "setting.webLinks.Dotted"], ["Plain", "setting.webLinks.Plain"]] as const;
const missingLinks = [["Weaker", "setting.missingLinks.Weaker"], ["Dashed", "setting.missingLinks.Dashed"], ["Alike", "setting.missingLinks.Alike"]] as const;
const authorMarks = [["Line", "setting.authors.Line"], ["Ground", "setting.authors.Ground"], ["Hidden", "setting.authors.Hidden"]] as const;
const pdfTones = [["Light", "setting.pdfTone.Light"], ["Warm", "setting.pdfTone.Warm"], ["Dark", "setting.pdfTone.Dark"]] as const;
const languages = [
  ["AsTheSystem", "setting.language.AsTheSystem"],
  ["English", "setting.language.English"],
  ["Chinese", "setting.language.Chinese"],
  ["Persian", "setting.language.Persian"],
] as const;
const kinds = [["Markdown", "setting.kind.Markdown"], ["Org", "setting.kind.Org"]] as const;
const sides = [[null, "setting.outlineSide.language"], [false, "setting.outlineSide.left"], [true, "setting.outlineSide.right"]] as const;
const workflows = [[true, "setting.workflow.now"], [false, "setting.workflow.todo"]] as const;

const aMonday = { year: 2024, month: 1, day: 1 };
const weekdays = [0, 1, 2, 3, 4, 5, 6].map((n) => [n, () => said(plusDays(aMonday, n), { weekday: "long" })] as const);
/** Logseq's own, without those that would make every day a page under another. */
const dayTitles = ["MMM do, yyyy", "MMMM do, yyyy", "do MMM yyyy", "do MMMM yyyy", "E, dd.MM.yyyy", "dd.MM.yyyy", "dd-MM-yyyy", "MM-dd-yyyy", "yyyy-MM-dd", "yyyy-MM-dd EEEE", "yyyy_MM_dd", "yyyyMMdd", "yyyy年MM月dd日"]
  .map((pattern) => [pattern, () => dayExample(pattern)] as const);
const dayExample = (pattern: string): string => `${pattern} — ${dayTitle(today(), pattern)}`;
const enters = [[false, "setting.enter.page"], [true, "setting.enter.own"]] as const;
const arrows = [["Shown", "setting.arrows.Shown"], ["Turned", "setting.arrows.Turned"], ["LeftAlone", "setting.arrows.LeftAlone"]] as const;

const backups = [[5, "setting.backups.5"], [10, "setting.backups.10"], [30, "setting.backups.30"], [100, "setting.backups.100"]] as const;

const LAST_WITH_NOTES = 0;
const carriesFrom = [[LAST_WITH_NOTES, "setting.carriesFrom.0"], [2, "setting.carriesFrom.2"], [3, "setting.carriesFrom.3"], [7, "setting.carriesFrom.7"], [14, "setting.carriesFrom.14"], [31, "setting.carriesFrom.31"]] as const;
const captureEnters = [[false, "setting.captureEnter.block"], [true, "setting.captureEnter.file"]] as const;

const daysAhead = [[0, "setting.daysAhead.0"], [3, "setting.daysAhead.3"], [7, "setting.daysAhead.7"], [14, "setting.daysAhead.14"], [31, "setting.daysAhead.31"]] as const;

export const categories = ["looks", "themes", "writing", "tasks", "files", "safety", "finding", "help", "keys", "about"] as const;
export type Category = typeof categories[number];

export const settings: readonly Line[] = [
  listed("looks", "language", languages, (now) => now.device.language, (language) => ({ device: { Language: language } })),
  choice("looks", "look", looks, (now) => now.device.dress.look, (look) => ({ device: { Look: look } })),
  listed("looks", "size", sizes, (now) => now.device.size, (size) => ({ device: { Size: size } }), (n) => `${sayNumber(n)}%`),
  choice<number | null | undefined>("looks", "accent", accents, ({ device: { dress } }) => (dress.own_accent === null ? dress.accent : undefined), (hue) => ({ device: { Accent: hue ?? null } })),
  listed("looks", "width", widths, (now) => now.device.dress.width, (width) => ({ device: { Width: width } }), (width) => say("setting.width.pixels", { n: width })),
  onOff("looks", "wide", (now) => now.device.dress.wide, (on) => ({ device: { Wide: on } })),
  listed("looks", "wideWidth", wideWidths, (now) => now.device.dress.wide_width, (width) => ({ device: { WideWidth: width } }), (width) => say("setting.width.pixels", { n: width ?? 0 })),
  choice("looks", "outlineSide", sides, (now) => now.device.outline_from_right, (right) => ({ device: { OutlineFromRight: right } })),
  onOff("looks", "pinsParents", (now) => now.device.pins_parents, (on) => ({ device: { PinsParents: on } })),
  onOff("looks", "countsFolded", (now) => now.device.dress.counts_folded, (on) => ({ device: { CountsFolded: on } })),
  onOff("looks", "shortNames", (now) => now.device.short_names, (on) => ({ device: { ShortNames: on } })),
  choice("looks", "pdfTone", pdfTones, (now) => now.device.pdf_tone, (tone) => ({ device: { PdfTone: tone } })),
  onOff("looks", "workspaces", (now) => now.device.workspaces, (on) => ({ device: { Workspaces: on } })),
  onOff("looks", "helpButton", (now) => now.device.help_button, (on) => ({ device: { HelpButton: on } })),
  onOff("looks", "tray", (now) => now.device.tray, (on) => ({ device: { Tray: on } })),
  { ...onOff("looks", "trayMinimized", (now) => now.device.tray_minimized, (on) => ({ device: { TrayMinimized: on } })), when: (now) => now.device.tray && seesMinimized() },
  { ...onOff("looks", "startsInTray", (now) => now.device.starts_in_tray, (on) => ({ device: { StartsInTray: on } })), when: (now) => now.device.tray },
  choice("themes", "colours", themes, (now) => now.device.dress.colours, (colours) => ({ device: { Colours: colours } })),
  choice<Style | null>("themes", "style", styles, (now) => now.device.dress.style, (style) => ({ device: { Style: style } })),
  aFont("textFont", false, (now) => now.device.dress.text_font, (font) => ({ device: { TextFont: font } })),
  aFont("titleFont", false, (now) => now.device.dress.title_font, (font) => ({ device: { TitleFont: font } })),
  aFont("codeFont", true, (now) => now.device.dress.code_font, (font) => ({ device: { CodeFont: font } })),
  choice("themes", "thread", threads, (now) => now.device.dress.thread, (is) => ({ device: { Thread: is } }), SMALL),
  choice("themes", "threadWidth", [1, 2, 3, 4].map(pixels), (now) => now.device.dress.thread_width, (is) => ({ device: { ThreadWidth: is } }), SMALL),
  choice("themes", "threadColour", threadColours, (now) => now.device.dress.thread_colour, (is) => ({ device: { ThreadColour: is } }), SMALL),
  { ...onOff("themes", "guideColours", (now) => !now.device.dress.one_guide, (on) => ({ device: { OneGuide: !on } }), SMALL), overruled: ({ device: { dress: { made } } }) => (made && ["light", "dark"].some((mode) => made[mode as "light" | "dark"]["--ls-guideline-color"]) ? "setting.guideColours.given" : null) },
  onOff("themes", "embedsShaded", (now) => now.device.dress.embeds_shaded, (on) => ({ device: { EmbedsShaded: on } }), SMALL),
  onOff("themes", "embedSources", (now) => now.device.dress.embed_sources, (on) => ({ device: { EmbedSources: on } }), SMALL),
  choice("themes", "webLinks", webLinks, (now) => now.device.dress.web_links, (is) => ({ device: { WebLinks: is } }), SMALL),
  choice("themes", "missingLinks", missingLinks, (now) => now.device.dress.missing_links, (is) => ({ device: { MissingLinks: is } }), SMALL),
  choice("themes", "authors", authorMarks, (now) => now.device.dress.authors, (is) => ({ device: { Authors: is } }), SMALL),
  onOff("writing", "pairs", (now) => now.device.closes_pairs, (on) => ({ device: { ClosesPairs: on } })),
  choice("writing", "enter", enters, (now) => now.device.own_words_first, (own) => ({ device: { OwnWordsFirst: own } })),
  onOff("writing", "blank", (now) => now.device.blank_behind_link, (on) => ({ device: { BlankBehindLink: on } })),
  onOff("writing", "videoPaste", (now) => now.device.video_paste, (on) => ({ device: { VideoPaste: on } })),
  listed("writing", "arrows", arrows, (now) => now.device.arrows, (are) => ({ device: { Arrows: are } })),
  onOff("writing", "wrapsCode", (now) => now.device.wraps_code, (on) => ({ device: { WrapsCode: on } })),
  onOff("writing", "documentMode", (now) => now.device.document_mode, (on) => ({ device: { DocumentMode: on } })),
  onOff("writing", "undoesHere", (now) => now.device.undoes_here, (on) => ({ device: { UndoesHere: on } })),
  onOff("writing", "documentEnter", (now) => now.graph.splits_in_document_mode, (on) => ({ graph: { SplitsInDocumentMode: on } }), SELDOM),
  onOff("writing", "outdenting", (now) => now.graph.logical_outdenting, (on) => ({ graph: { LogicalOutdenting: on } })),
  aText("writing", "quiet", (now) => now.graph.quiet.map(saidName).join(", "), (names) => ({ graph: { Quiet: names.split(/[,，]/).filter((name) => name.trim() !== "").map(propertyName) } }), inQuiet),
  aText("files", "fileNames", (now) => now.device.file_names, (pattern) => ({ device: { FileNames: pattern } }), inFileName),
  aText("files", "drawioProgram", (now) => now.device.drawio_program, (program) => ({ device: { DrawioProgram: program } })),
  aText("files", "excalidrawProgram", (now) => now.device.excalidraw_program, (program) => ({ device: { ExcalidrawProgram: program } })),
  choice("files", "kind", kinds, (now) => now.graph.preferred_kind, (kind) => ({ graph: { PreferredKind: kind } })),
  listed("tasks", "dayTitle", dayTitles, (now) => now.graph.day_title, (pattern) => ({ graph: { DayTitle: pattern } }), dayExample),
  listed("tasks", "weekday", weekdays, (now) => now.graph.first_weekday, (day) => ({ graph: { FirstWeekday: day } })),
  onOff("tasks", "offersToCarry", (now) => now.device.offers_to_carry, (on) => ({ device: { OffersToCarry: on } })),
  onOff("tasks", "carriesOutline", (now) => now.device.carries_outline, (on) => ({ device: { CarriesOutline: on } })),
  onOff("tasks", "carriesHeading", (now) => now.device.carries_heading, (on) => ({ device: { CarriesHeading: on } })),
  listed("tasks", "carriesFrom", carriesFrom, (now) => now.device.carries_from, (days) => ({ device: { CarriesFrom: days } })),
  choice("tasks", "workflow", workflows, (now) => now.graph.later_now, (is) => ({ graph: { LaterNow: is } })),
  aTemplate("tasks", "dayTemplate", (now) => now.graph.day_template, (name) => ({ graph: { DayTemplate: name } })),
  { ...onOff("tasks", "datedWithToday", (now) => now.graph.dated_with_today, (on) => ({ graph: { DatedWithToday: on } })), saidBy: arrangesIt },
  { ...listed("tasks", "daysAhead", daysAhead, (now) => now.graph.days_ahead, (days) => ({ graph: { DaysAhead: days } })), saidBy: arrangesIt },
  onOff("tasks", "timeTracking", (now) => now.graph.time_tracking, (on) => ({ graph: { TimeTracking: on } })),
  onOff("tasks", "clockSeconds", (now) => now.graph.clock_seconds, (on) => ({ graph: { ClockSeconds: on } }), SELDOM),
  choice("writing", "captureEnter", captureEnters, (now) => now.device.capture_enter_files, (yes) => ({ device: { CaptureEnterFiles: yes } })),
  onOff("writing", "captureReady", (now) => now.device.capture_ready === true, (on) => ({ device: { CaptureReady: on } })),
  aText("writing", "captureKey", (now) => now.device.capture_key, (key) => ({ device: { CaptureKey: key } })),
  onOff("writing", "referenceZooms", (now) => now.device.reference_zooms, (on) => ({ device: { ReferenceZooms: on } })),
  onOff("writing", "habits", (now) => now.device.habits, (on) => ({ device: { Habits: on } }), SEARCH),
  onOff("writing", "pinyin", (now) => now.device.pinyin, (on) => ({ device: { Pinyin: on } }), SEARCH),
  onOff("writing", "accents", (now) => now.graph.accents_count, (on) => ({ graph: { AccentsCount: on } }), SEARCH),
  listed("safety", "backups", backups, (now) => now.device.backups, (count) => ({ device: { Backups: count } })),
  aPage("finding", "home", (now) => now.graph.home, (page) => ({ graph: { Home: page } })),
];

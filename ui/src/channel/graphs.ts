// The graphs of this computer: which there are, and to open one. A refusal is thrown, as a sentence to be shown.
import { invoke } from "@tauri-apps/api/core";
import type { Choice, Listed, PublishChoice, PublishedSite, PublishRequest, SitePlace, ToPublish } from "./generated/types";

export const graphs = {
  list: (): Promise<readonly Listed[]> => invoke<readonly Listed[]>("graphs_listed"),
  /** `isNew`: in a window beside this one, else instead of it. `was`: the drawer of a graph that lies there now. */
  // True only when the app is closing this window.
  open: (folder: string, isNew: boolean, was: string | null = null): Promise<boolean> => invoke<boolean>("open_graph", { folder, isNew, was }),
  make: (above: string, name: string, isNew: boolean): Promise<boolean> => invoke<boolean>("make_graph", { above, name, isNew }),
  unlist: (drawer: string): Promise<void> => invoke<void>("unlist_graph", { drawer }),
  placeForNew: (): Promise<string> => invoke<string>("place_for_graph"),
  showFolder: (folder: string): Promise<void> => invoke<void>("show_folder", { folder }),
  /** What a website would hold (chapter 15). */
  toPublish: (choice: PublishChoice, place: SitePlace): Promise<ToPublish> => invoke<ToPublish>("to_publish", { choice, place }),
  publishedLast: (): Promise<SitePlace> => invoke<SitePlace>("published_last"),
  publish: (request: PublishRequest): Promise<PublishedSite> => invoke<PublishedSite>("publish_site", { request }),
  /** The system's own box. */
  chooseFolder: (title: string, choose: string, cancel: string): Promise<string | null> => invoke<string | null>("choose_path", { title, choose, cancel, program: false }),
  chooseProgram: (title: string, choose: string, cancel: string): Promise<string | null> => invoke<string | null>("choose_path", { title, choose, cancel, program: true }),
  /** What the window for choosing a graph begins with. */
  choice: (): Promise<Choice> => invoke<Choice>("choice"),
  /** Shows this page of the Guide. `afresh`: of a new one; the folder of the one before. */
  guide: (page: string | null, afresh: boolean): Promise<string | null> => invoke<string | null>("open_guide", { page, afresh }),
};

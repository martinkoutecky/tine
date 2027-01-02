// The home page (chapter 07): the one the settings name, else the journals.
import type { PageName, Show } from "../channel";
import type { Frame } from "./frame";
import { isSame } from "./names";

export const homeOf = (frame: Frame): Show => {
  const { home } = frame.settings;
  return home === null ? "Journal" : { Page: frame.leads(home) };
};
export const isHome = (frame: Frame, name: PageName): boolean => isSame(homeOf(frame), { Page: name });
export const toggleHome = (frame: Frame, name: PageName): Promise<boolean> => frame.set({ Home: isHome(frame, name) ? null : name });

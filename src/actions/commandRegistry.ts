import type { JSX } from "solid-js";
import type { Msg } from "../i18n";

export type CommandHandler = (...args: any[]) => any;
export type MenuActionItem = { id?: string; label: Msg; run: () => void; danger?: boolean };
export type MenuSectionContributor = (ctx: any) => readonly MenuActionItem[];
export type MenuSectionRenderer = (props: any) => JSX.Element;
export interface DynamicCommand { readonly id: string; readonly title: string; readonly defaultBinding?: string; /** `null`: chosen when no block was edited. Absent: ask now. */ run(focusedBlock?: unknown | null): Promise<void>; }
export interface DynamicCommandSource { commands(): readonly DynamicCommand[]; captureFocusedBlock(): unknown | null; }
export interface CommandRegistry {
  registerCommands(feature: string, handlers: Readonly<Record<string, CommandHandler>>): void;
  registerMenuSection(feature: string, section: MenuSectionContributor | MenuSectionRenderer): void;
  registerDynamicCommands(feature: string, source: DynamicCommandSource): void;
}
const commands: Record<string, CommandHandler> = Object.create(null);
const menuSections: Record<string, MenuSectionContributor | MenuSectionRenderer> = Object.create(null);
const dynamicSources: Record<string, DynamicCommandSource> = Object.create(null);

export const registerCommands: CommandRegistry["registerCommands"] = (_feature, handlers) => { Object.assign(commands, handlers); };
export const registerMenuSection: CommandRegistry["registerMenuSection"] = (feature, section) => { menuSections[feature] = section; };
export const registerDynamicCommands: CommandRegistry["registerDynamicCommands"] = (feature, source) => { dynamicSources[feature] = source; };
export const runCommand = <T = unknown>(id: string, ...args: unknown[]): T | undefined => commands[id]?.(...args) as T | undefined;
export const menuSection = (feature: string): MenuSectionContributor | MenuSectionRenderer | undefined => menuSections[feature];
export const menuSectionItems = (feature: string, ctx: unknown): readonly MenuActionItem[] => (menuSections[feature] as MenuSectionContributor | undefined)?.(ctx) ?? [];
export const dynamicCommandSources = (): readonly DynamicCommandSource[] => Object.values(dynamicSources);
export const captureDynamicFocusedBlock = (): unknown | null => {
  for (const source of Object.values(dynamicSources)) { const block = source.captureFocusedBlock(); if (block !== null) return block; }
  return null;
};
export const markCommandConsumer = (): void => { (globalThis as Record<symbol, unknown>)[Symbol.for("tine.commandRegistryLoaded")] = true; };

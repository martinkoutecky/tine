import { backend } from "./interface";
import type { AppPlatform } from "./interface/ipc.gen";

let platformPromise: Promise<AppPlatform> | null = null;

export async function platformKind(): Promise<AppPlatform> {
  if (!platformPromise) platformPromise = backend().appPlatform();
  return platformPromise;
}

export async function isMobile(): Promise<boolean> {
  const kind = await platformKind();
  return kind === "android" || kind === "ios";
}

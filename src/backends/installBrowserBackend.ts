import { installBackend, isPublishedExport } from "../interface";
import { browserMockBackend } from "./browserMock";
import { publishedBackend } from "./publishedBackend";

installBackend?.(() => isPublishedExport() ? publishedBackend() : browserMockBackend(),
  async (call, owner) => (await import("../document")).listShareIntake(call, owner));

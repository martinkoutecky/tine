import { installBackend, isPublishedExport } from "../interface";
import { browserMockBackend } from "./browserMock";
import { publishedBackend } from "./publishedBackend";

installBackend?.(() => isPublishedExport() ? publishedBackend() : browserMockBackend());

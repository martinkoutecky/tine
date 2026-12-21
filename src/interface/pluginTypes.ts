export interface ManagedPlugin {
  manifest: {
    schemaVersion: 1;
    id: string;
    name: string;
    version: string;
    apiVersion: "0.2" | "0.3";
    description: string;
    author: string;
    license: string;
    source: string;
    entry: string;
    platforms: Array<"desktop" | "android" | "ios">;
    capabilities: Array<
      | "commands.register" | "slash-commands.register" | "block-decorations.register"
      | "graph.read.visible" | "graph.write.block" | "settings.read" | "settings.write"
    >;
    settings?: Array<
      | { key: string; label: string; description: string; type: "boolean"; default: boolean }
      | { key: string; label: string; description: string; type: "enum"; default: string; choices: Array<{ value: string; label: string }> }
      | { key: string; label: string; description: string; type: "number"; default: number; min: number; max: number; step?: number }
      | { key: string; label: string; description: string; type: "string"; default: string; maxLength: number }
      | { key: string; label: string; description: string; type: "color"; default: string }
    >;
    portedFrom?: {
      ecosystem: "logseq" | "obsidian" | "other";
      name: string; source: string; revision: string; license: string; authors: string[];
      relationship: "behavioral-port" | "source-derived";
    };
    contributions?: {
      commands?: Array<{ id: string; title: string; description?: string; defaultBinding?: string; platforms?: Array<"desktop" | "android" | "ios"> }>;
      slashCommands?: Array<{ id: string; title: string; insertText?: string; platforms?: Array<"desktop" | "android" | "ios"> }>;
      blockDecorations?: Array<{ id: string; kind: "thread-lines" | "badge"; platforms?: Array<"desktop" | "android" | "ios"> }>;
    };
    aiDevelopment?: "none" | "assisted" | "primary";
  };
  storageId: string;
  storageVersion: string;
  sha256: string;
  selected: boolean;
  enabled: boolean;
  running: boolean;
  settings: Record<string, string | number | boolean>;
  error?: string;
}

export interface RegistryTheme {
  id: string;
  name: string;
  description: string;
  source: string;
  license: string;
  aiDevelopment: "none" | "assisted" | "primary";
  versions: Array<{
    version: string;
    apiVersion: string;
    modes: Array<"light" | "dark">;
    manifestSha256: string;
    manifestUrl: string;
    audit: {
      status: "passed";
      url: string;
      sha256: string;
      risk: "low" | "review" | "elevated";
      automatedDisposition: "publish" | "quarantine" | "reject";
      manualApproval: boolean;
      checkedAt: string;
    };
    publishedAt: string;
  }>;
}

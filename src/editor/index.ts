// The editor's door: which engine a block activation mounts, the device's engine choice, and the engine's preload.
// The CodeMirror engine module itself is never exported here: it stays a lazily loaded chunk.
export { cm6EditorEnabled, initCm6EditorSetting, setCm6EditorEnabled } from "./cm6Setting";
export { EditorGate } from "./EditorGate";
export { preloadChosenEditor } from "./windowEngine";

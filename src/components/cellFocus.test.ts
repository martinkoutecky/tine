import { expect, it } from "vitest";
import { createRoot, createSignal } from "solid-js";
import { cellSel, ownSelectionSurface, clearSelection, selectBlock, selectedIds } from "../actions";
import { splitPane, setFocusedPaneId, resetPaneLayoutToSingle } from "../navigation/panes";
import { loadFeed, resetStore, startEditing, endEdit } from "../document";
import { setCellSel, lastCellFor } from "../sheet/selection";
import { invalidateBinding } from "../binding";

it("focus alone ends a range, only binding change forgets its coordinates",()=>{
  const right=splitPane("main","row")!;
  setFocusedPaneId("main");
  const stop=createRoot(stop=>{ownSelectionSurface("main");return stop;});
  try{
    const focus={row:1,col:1};
    setCellSel({kind:"range",gridId:"g",surfaceId:"main",anchor:{row:0,col:0},focus});
    expect(cellSel()?.kind).toBe("range");
    setFocusedPaneId(right);
    expect(cellSel()).toBeNull();
    expect(lastCellFor("g","main")).toEqual(focus);
    invalidateBinding();
    expect(lastCellFor("g","main")).toBeNull();
  }finally{stop();setCellSel(null);resetPaneLayoutToSingle();}
});
it("an unrelated route and outline clear preserve a cell, an outline edit ends it",()=>{
  loadFeed([{name:"View",title:"View",kind:"page",pre_block:null,blocks:[{id:"b",raw:"value",children:[],collapsed:false}]}]);
  const [route,go]=createSignal(0);
  const stop=createRoot(stop=>{ownSelectionSurface("main",route);ownSelectionSurface("sidebar");return stop;});
  try{
    setCellSel({gridId:"g",surfaceId:"sidebar",row:0,col:0});
    clearSelection();
    go(1);
    expect(cellSel()?.gridId).toBe("g");
    startEditing("b",0,null);
    expect(cellSel()).toBeNull();
    endEdit("blur");
    selectBlock("b",null,"main");
    setCellSel(null);
    expect(selectedIds()).toEqual(["b"]);
    go(2);
    expect(selectedIds()).toEqual([]);
  }finally{stop();setCellSel(null);clearSelection();resetStore();}
});

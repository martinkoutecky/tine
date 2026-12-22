import { expect, it, vi } from "vitest";
import { batch, createComputed, createRoot, createSignal } from "solid-js";
import { backend } from "../interface/backend";
import { cellSel, cellOwner, ownSelectionSurface, sheetSurfaceKey, selectBlock, selectedIds } from "../actions";
import { loadFeed, resetStore, startEditing, endEdit } from "../document";
import { invalidateBinding } from "../binding";
import { setCellSel, rebaseSelectedCell, rebaseSelectedRange } from "../sheet/selection";

it.each([1, 32])("a route retires only its selected sheet among %i others", count => {
  const [route,go] = createSignal(0);
  let reads=0, updates=0, unrelated=0;
  const get=vi.spyOn(backend(),"getPage"), submit=vi.spyOn(backend(),"pageSubmit");
  const dispose=createRoot(stop=>{
    ownSelectionSurface("main",()=>{reads++;return route();});
    createComputed(()=>{cellSel("grid");updates++;});
    for(let i=0;i<count;i++)createComputed(()=>{cellSel("other"+i);unrelated++;});
    return stop;
  });
  const point={gridId:"grid",surfaceId:"main",row:0,col:0};
  try {
    setCellSel(point);
    reads=updates=unrelated=0;
    go(1);
    expect(cellSel()).toBeNull();
    expect([reads,updates,unrelated,get.mock.calls.length,submit.mock.calls.length]).toEqual([1,1,0,0,0]);
  } finally {dispose();setCellSel(null);vi.restoreAllMocks();}
});

it("a nested cell keeps the host through outer grid redraw, movement and sheet edit",()=>{
  loadFeed([{name:"View",title:"View",kind:"page",pre_block:null,blocks:[{id:"b",raw:"value",children:[],collapsed:false}]}]);
  const [route,go]=createSignal(0);
  const surfaceId=sheetSurfaceKey("outer","main");
  const point={gridId:"inner",surfaceId,row:0,col:0};
  const page=createRoot(stop=>{ownSelectionSurface("main",route);return stop;});
  const outer=createRoot(stop=>{ownSelectionSurface(surfaceId,undefined,"main");return stop;});
  try {
    setCellSel(point);
    startEditing("b",0,cellOwner(point));
    expect(cellSel()).toMatchObject({gridId:"inner"});
    endEdit("blur");
    outer();
    expect(cellSel()).toMatchObject({gridId:"inner"});
    setCellSel({...point,col:1});
    go(1);
    expect(cellSel()).toBeNull();
  }finally{outer();page();resetStore();}
});
it.each(["cell","range"])("a sorted %s keeps its occurrence until that occurrence ends",kind=>{
  const mount=()=>createRoot(stop=>{ownSelectionSurface("results");return stop;});
  const old=mount(), current=mount();
  const base={gridId:"board",surfaceId:"results"};
  try {
    if(kind==="cell"){
      setCellSel({...base,row:0,col:0,rowId:"id"});
      rebaseSelectedCell("board","results","id",{row:2,col:1});
      expect(cellSel()).toMatchObject({row:2,col:1});
    }else{
      setCellSel({...base,kind:"range",anchor:{row:0,col:0},focus:{row:1,col:1},anchorRowId:"id",focusRowId:"two"});
      rebaseSelectedRange("board","results","id",{row:2,col:0},"two",{row:0,col:1});
      expect(cellSel()).toMatchObject({anchor:{row:2,col:0}});
    }
    old();expect(cellSel()).toBeTruthy();
    current();expect(cellSel()).toBeNull();
  }finally{current();old();setCellSel(null);}
});
it("an occurrence retired by yielding the outline cannot install a cell",()=>{
  loadFeed([{name:"View",title:"View",kind:"page",pre_block:null,blocks:[{id:"b",raw:"value",children:[],collapsed:false}]}]);
  const dispose=createRoot(stop=>{ownSelectionSurface("child");return stop;});
  selectBlock("b",null,"main");
  const cleanup=createRoot(stop=>{createComputed(()=>{if(!selectedIds().length)dispose();});return stop;});
  try {
    setCellSel({gridId:"grid",surfaceId:"child",row:0,col:0});
    expect(cellSel()).toBeNull();
  }finally{cleanup();dispose();resetStore();}
});

it.each(["same","changed","gone","cleared","binding","replace"])("withdraw during a %s place transition",kind=>{
  const mount=(name:string)=>createRoot(stop=>{
    ownSelectionSurface("place",()=>({name}),undefined,{equals:(a,b)=>a.name===b.name});
    return stop;
  });
  const old=mount("A");
  let next:(()=>void)|undefined;
  const point={gridId:"sheet",surfaceId:"place",row:0,col:1};
  try {
    setCellSel(point);
    batch(()=>{
      old();
      expect(cellSel()).toBeNull();
      if(kind==="cleared")setCellSel(null);
      if(kind==="binding")invalidateBinding();
      if(kind==="replace")setCellSel({...point,surfaceId:"elsewhere",col:2});
      if(kind!=="gone")next=mount(kind==="changed"?"B":"A");
    });
    if(kind==="same")expect(cellSel()).toMatchObject(point);
    else if(kind==="replace")expect(cellSel()?.surfaceId).toBe("elsewhere");
    else expect(cellSel()).toBeNull();
    next?.();
    if(kind==="same")expect(cellSel()).toBeNull();
  }finally{setCellSel(null);next?.();old();}
});

import { readNow } from "../tests/shownNow.test.support";
import { expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { mainPaneRouter as main } from "../navigation/router";
import { closePane, paneRouter, resetPaneLayoutToSingle, setFocusedPaneId, splitPane } from "../navigation/panes";
import { installKeybindings } from "../actions/keybindings";

import { cellSel, clearSelection, exitPaneSelect } from "../actions";
import { setCellSel, rowSeamSel, colSeamSel } from "../sheet/selection";
import { undo, resetStore, node, setCollapsed, setRaw, setBlockProperty, editingId, endEdit } from "../document";
import { setGraphMeta } from "../graphSession";
import { applySidebarSession, setRightSidebar } from "../ui";
import { RightSidebar } from "../shell/RightSidebar";

import { PaneTree } from "../App";
import { togglePaneMaximize, layoutRoot, moveActiveTabToPane } from "../navigation/panes";
import { closeOtherRightSidebarItems, setAllRightSidebarItemsCollapsed } from "../ui";
import { revealOutlineBlock } from "../navigation/outlineViewport";
import { applyGraphChange } from "../document";
import { extendCellSelectionTo } from "../sheet/selection";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { resetSharedQueryResultsForTests } from "../query/queryResultCache";
const choices = (s:string) => s.split(" ");

const route = (name:string) => ({kind:"page",name,pageKind:"page"} as const);
function block(id:string,raw:string,children:any[] = []) { return {id,raw,children,collapsed:false}; }
function page(name:string) {
  const grid = {...block("g","Grid\ntine.view:: grid",[0,1,2,3].map(i=>block("r"+i,"",[0,1,2,3].map(j=>block("c"+i+j,String.fromCharCode(65+4*i+j)))))),properties:[["tine.view","grid"] as [string,string]]};
  return {id:"pages/"+name+".md",name,title:name,kind:"page" as const,pre_block:null,blocks:
    name==="Host"?[block("group","Parent",[block("embed",hostRaw)]),...extra]:
    name==="Search"?[block("query","{{tine-query @block AND task = 'TODO'}}")]:
    name==="Nested"?[sheet("outer",[block("or","",[block("oc","Container",[grid])])])]:
    name==="Table"?[table]:
    name!=="Other"?[block("top","Group",[grid]),block("link","[[Other]]"),block("zoom","Zoom here")]:
    [block("other","Destination")]};
}
function grid() {
  return node("g")?.children.map(r=>node(r).children.map(c=>node(c).raw||"_").join("")).join("/");
}
function select(shape:string,surfaceId:string) {
  const base = {gridId:"g",surfaceId};
  if(shape==="cell") setCellSel({...base,row:1,col:1});
  else if(shape==="row-seam") setCellSel(rowSeamSel("g",2,1,surfaceId));
  else if(shape==="col-seam") setCellSel(colSeamSel("g",2,1,surfaceId));
  else setCellSel({...base,kind:"range",anchor:{row:shape==="columns"?0:1,col:shape==="rows"?0:1},
    focus:{row:shape==="columns"?3:2,col:shape==="rows"?3:2}});
}
function send(win:Window & typeof globalThis, command:string) {
  const opts={bubbles:true,cancelable:true};
  if(command==="Paste") {
    const ev=new win.Event("paste",opts);
    Object.defineProperty(ev,"clipboardData",{value:{getData:()=>"Z"}});
    return !win.document.body.dispatchEvent(ev);
  }
  const key=({Cut:"x",Copy:"c",type:"q",Down:"d",Right:"r",moveUp:"ArrowUp",moveDown:"ArrowDown",moveLeft:"ArrowLeft",moveRight:"ArrowRight",extend:"ArrowRight",selectAll:"a"} as Record<string,string>)[command]??command;
  return !win.document.body.dispatchEvent(new win.KeyboardEvent("keydown",{...opts,key,shiftKey:command==="extend",ctrlKey:key!==command&&command!=="type"&&command!=="extend"}));
}
async function ready(test:()=>unknown,host:HTMLElement) {
  for(let i=0;i<80;i++){if(test())return;await Promise.resolve();}
  await vi.waitFor(()=>expect(!!test(),host.textContent??"").toBe(true));
}

let extra:any[]=[];
let hostRaw="";
const EMBED="{{embed [[Cold]]}}";
const hosted=choices("fold scroll unfoldArrow embedGoneFold foldSelf cardFoldSelf colour beside inlineColour inlineGone macroColour macroGone twinOne selfFoldGone cardGone");
function sheet(id:string,children:any[]) {
  return {...block(id,"Grid\ntine.view:: grid",children),properties:[["tine.view","grid"] as [string,string]]};
}
const table={...block("table","Table\ntine.view:: table\ntine.fields:: points=number\ntine.filter:: points > 2",
  [3,5].map(i=>({...block("t"+i,"Three\npoints:: "+i),properties:[["points",String(i)]]}))),
  properties:[["tine.view","table"],["tine.fields","points=number"],["tine.filter","points > 2"]]};
// F is the cell at row 1, column 1 of ABCD/EFGH/IJKL/MNOP; "_" is an emptied cell. Each outcome is what the
// user has before the key (live, highlight), whether the key was taken, and the sheet and selection after it.
const F = ["cell", 1, 1];
const KEPT = { live: F, highlight: true, handled: true, value: "ABCD/E_GH/IJKL/MNOP", end: F, editor: false };
const ENDED = { live: null, highlight: false, handled: false, value: "ABCD/EFGH/IJKL/MNOP", end: null, editor: false };
const outcomes: Record<string, object> = {
  cardUndo: { ...KEPT, route: "Other" },
  cardCloseOthers: { ...KEPT, route: "Other" },
  cardCollapseExpand: { ...KEPT, route: "Other" },
  // A collapsed card draws no cell: the key is not taken and the selection ends.
  cardCollapsed: { ...ENDED, live: F, route: "Other" },
  // Chosen in a card that was folded and opened before: closing the card ends it.
  cardReopenedClosed: { ...ENDED, route: "Other" },
  scroll: { ...KEPT, route: "Host" },
  fold: { ...KEPT, route: "Host" },
  unfoldArrow: { ...KEPT, value: "ABCD/EFGH/IJKL/MNOP", end: ["col-seam", 2], route: "Host" },
  max: { ...KEPT, route: "Cold" },
  restore: { ...KEPT, route: "Cold" },
  hide: { ...ENDED, route: "Cold" },
  closeOther: { ...KEPT, route: "Cold" },
  split: { ...ENDED, route: "Cold" },
  splitKeep: { ...KEPT, route: "Cold" },
  moveTab: { ...ENDED, route: "Other" },
  background: { ...KEPT, route: "Cold" },
  tabTab: { ...KEPT, value: "ABCD/EFGH/IJKL/MNOP", end: ["cell", 1, 2], route: "Cold" },
  shiftLeft: { ...KEPT, value: "ABCD/EFGH/IJKL/MNOP", end: ["range", 1, 1, 1, 0], route: "Cold" },
  shiftRight: { ...KEPT, value: "ABCD/EFGH/IJKL/MNOP", end: ["range", 1, 1, 1, 2], route: "Cold" },
  shiftUp: { ...KEPT, value: "ABCD/EFGH/IJKL/MNOP", end: ["range", 1, 1, 0, 1], route: "Cold" },
  shiftDown: { ...KEPT, value: "ABCD/EFGH/IJKL/MNOP", end: ["range", 1, 1, 2, 1], route: "Cold" },
  insertRow: { ...KEPT, live: ["row-seam", 2], highlight: false, value: "ABCD/EFGH/__/IJKL/MNOP", end: ["cell", 2, 1], editor: true, route: "Cold" },
  insertCol: { ...KEPT, live: ["col-seam", 2], highlight: false, value: "AB_CD/EF_GH/IJ_KL/MN_OP", end: ["cell", 1, 2], editor: true, route: "Cold" },
  deleteRow: { ...KEPT, live: ["row-seam", 2], highlight: false, value: "ABCD/EFGH/MNOP", end: ["cell", 2, 1], route: "Cold" },
  deleteCol: { ...KEPT, live: ["col-seam", 2], highlight: false, value: "ABD/EFH/IJL/MNP", end: ["cell", 1, 2], route: "Cold" },
  filter: {live: null, handled: false, editor: null, raw: "Three\npoints:: 5"},
  nested: { ...KEPT, route: "Nested" },
  nestedLeave: { ...ENDED, route: "Other" },
  query: { ...KEPT, route: "Search" },
  queryLeave: { ...ENDED, route: "Other" },
  inside: { ...ENDED, value: "F", route: "Fresh" },
  // A title changed by another program is the same page under a new name: nothing is left.
  outside: { ...KEPT, route: "Fresh" },
  click: {live: null, handled: false, raw: "Grid\ntine.view:: grid", value: "ABCD/EFGH/IJKL/MNOP", cols: 4, editor: false},
  drag: {live: null, handled: false, raw: "Grid\ntine.view:: grid", value: "ABCD/EFGH/IJKL/MNOP", cols: 4, editor: false},
  stayClick: {live: ["col-seam", 1], handled: true, raw: "Grid\ntine.view:: grid", value: "AqBCD/E_FGH/I_JKL/M_NOP", cols: 5, editor: true},
  stayDrag: {live: null, handled: false, raw: "Grid\ntine.view:: grid\ntine.col-widths:: 0=160", value: "ABCD/EFGH/IJKL/MNOP", cols: 4, editor: false},
  immediate: { ...ENDED, route: "Other" },
  embedGoneFold: { ...ENDED, route: "Host" },
  foldSelf: { ...KEPT, route: "Host" },
  cardFoldSelf: { ...KEPT, route: "Other" },
  colour: { ...KEPT, route: "Host" },
  beside: { ...KEPT, route: "Host" },
  inlineColour: { ...KEPT, route: "Host" },
  inlineGone: { ...ENDED, route: "Host" },
  macroColour: { ...KEPT, route: "Host" },
  macroGone: { ...ENDED, route: "Host" },
  twinOne: { ...KEPT, route: "Host" },
  selfFoldGone: { ...ENDED, route: "Host" },
  cardGone: { ...ENDED, route: "Other" },
};
const tick=async()=>{for(let i=0;i<30;i++)await Promise.resolve();};
function position(){
  const s=cellSel();
  return !s?null:s.kind==="cell"?[s.kind,s.row,s.col]:s.kind==="range"?[s.kind,s.anchor.row,s.anchor.col,s.focus.row,s.focus.col]:[s.kind,s.at];
}
it.each(Object.keys(outcomes))("%s",async event=>{
  const card=event.startsWith("card"), gesture=/click|drag/i.test(event);
  hostRaw=event==="beside"||event.startsWith("inline")?"Note "+EMBED:event.startsWith("macro")?"{{mycold}}":event==="twinOne"?EMBED+" and "+EMBED:EMBED;
  const cardName=hosted.includes(event)?"Host":"Cold";
  const name=card?"Other":hosted.includes(event)?"Host":event.startsWith("nested")?"Nested":event.startsWith("query")?"Search":event==="filter"?"Table":"Cold";
  extra=event==="scroll"?Array.from({length:1999},(_,i)=>block("b"+i,"Row "+i)):[];
  const watchers=new Map<Element,Set<IntersectionObserverCallback>>();
  if(extra.length)vi.stubGlobal("IntersectionObserver",class {
    constructor(private callback:IntersectionObserverCallback){}
    observe(el:Element){if(!watchers.has(el))watchers.set(el,new Set());watchers.get(el)!.add(this.callback);
      if(!el.hasAttribute("data-outline-window"))queueMicrotask(()=>this.callback([{target:el,isIntersecting:true} as IntersectionObserverEntry],{} as IntersectionObserver));}
    unobserve(el:Element){watchers.get(el)?.delete(this.callback);}
    disconnect(){for(const set of watchers.values())set.delete(this.callback);}
  });
  const path="pages/Cold.md";
  const renamed={...page("Fresh"),id:path,rev:"new",pre_block:"title:: Fresh"};
  let fresh=false;
  vi.spyOn(backend(),"getPage").mockImplementation(async n=>n==="Fresh"?renamed:page(n));
  vi.spyOn(backend(),"getPageByPath").mockImplementation(async p=>fresh&&p===path?renamed:page(p.slice(6,-3)));
  vi.spyOn(backend(),"renameOffer").mockResolvedValue({kind:"rename"});

  vi.spyOn(backend(),"renamePage").mockImplementation(async()=>{fresh=true;return {home_page:null,skipped_conflicted_referrers:[],site_exceptions:[],outcome:"renamed" as const,renamed:[{from:"Cold",to:"Fresh",path}],touched:[]};});
  const run=vi.spyOn(backend(),"queryRun").mockImplementation(async()=>({rev:"0",answer:blockRunResult([{page:"Cold",kind:"page",blocks:page("Cold").blocks[0].children, ...readNow()}])}));
  if(event.startsWith("macro"))setGraphMeta({macros:{mycold:EMBED}} as never);
  const off=installKeybindings();
  main.replaceActiveRoute(["inside","outside"].includes(event)?{...route(name),path}:route(name));
  if(event==="moveTab")main.openInNewTab(route("Other"),false);
  let pane="";
  if(["max","restore","hide","closeOther","moveTab"].includes(event)){
    pane=splitPane("main","row",{focusNew:false})!;
    paneRouter(pane).replaceActiveRoute(route("Other"));
    setFocusedPaneId("main");
  }
  if(card)applySidebarSession({right:true,items:[{kind:"page",name:cardName,pageKind:"page"},{kind:"page",name:"Other",pageKind:"page"}]});
  const host=document.createElement("div"); document.body.append(host);
  const stop=render(()=><><PaneTree node={layoutRoot()} path={[]}/><RightSidebar/></>,host);
  const cell=()=>host.querySelector<HTMLElement>('.sheet-cell[data-block-id="c11"]');
  try {
    if(name==="Table"){
      await ready(()=>host.querySelector(".sheet-title-header"),host);
      setCellSel({gridId:"table",surfaceId:"main",row:0,col:0});
      expect(extendCellSelectionTo("table", {row:1,col:0}, "main")).toBe(true);
      expect(cellSel()?.kind).toBe("range");
      setRaw("t3","Three\npoints:: 0");await tick();
      expect({live:position(),handled:send(window,"Enter"),editor:editingId(),raw:node("t5").raw}).toEqual(outcomes[event]);
      return;
    }
    await ready(cell,host);
    if(name==="Search")expect(run).toHaveBeenCalled();
    if(name==="Nested")expect(cell()!.parentElement!.closest(".sheet-cell")).toBeTruthy();
    if(event==="cardReopenedClosed"){
      for(const collapsed of [true,false])setAllRightSidebarItemsCollapsed(collapsed);
      await ready(cell,host);
    }
    const surface=cell()!.dataset.sheetSurfaceId!;
    const pointer=(type:string,x:number)=>new MouseEvent(type,{bubbles:true,cancelable:true,button:0,clientX:x,clientY:15});
    if(gesture){
      const g=cell()!.parentElement!;
      for(const c of g.querySelectorAll<HTMLElement>(":scope > .sheet-cell")){
        const x=Number(c.dataset.col)*100,y=Number(c.dataset.row)*30;
        c.getBoundingClientRect=()=>({left:x,right:x+100,top:y,bottom:y+30,width:100,height:30} as DOMRect);
      }
      expect(g.dispatchEvent(pointer("pointerdown",100))).toBe(false);
      if(/drag/i.test(event))window.dispatchEvent(pointer("pointermove",160));
      if(!event.startsWith("stay")){main.replaceActiveRoute(route("Other"));await ready(()=>!cell(),host);}
      window.dispatchEvent(pointer("pointerup",160));
      const live=position();
      const handled=send(window,"type");await tick();
      expect({live,handled,raw:node("g").raw,value:grid(),cols:node("r1").children.length,editor:!!editingId()}).toEqual(outcomes[event]);
      return;
    }
    const shape=event.endsWith("Row")?"row-seam":event.endsWith("Col")?"col-seam":"cell";
    select(shape,surface);
    expect(cellSel()?.surfaceId).toBe(surface);
    if(event==="cardUndo"){
      send(window,"Delete");expect(node("c11").raw).toBe("");
      expect(undo()).toBe(true);expect(node("c11").raw).toBe("F");
    }
    if(event==="cardCloseOthers")closeOtherRightSidebarItems(0);
    if(event==="cardReopenedClosed")closeOtherRightSidebarItems(1);
    if(event.startsWith("cardCollapse")){
      setAllRightSidebarItemsCollapsed(true);expect(cell()).toBeNull();
      if(event==="cardCollapseExpand")setAllRightSidebarItemsCollapsed(false);
    }
    if(["foldSelf","cardFoldSelf","selfFoldGone"].includes(event)){
      const toggle=()=>host.querySelector<HTMLButtonElement>('.ls-block[data-block-id="embed"] > .block-main .collapse-toggle')!;
      toggle().click();await tick();expect(cell()).toBeNull();
      if(event==="selfFoldGone")setRaw("embed","Former host");else toggle().click();
    }
    else if(event==="colour"||event==="inlineColour"||event==="macroColour")setBlockProperty("embed","background-color","yellow");
    else if(event==="inlineGone"||event==="cardGone"||event==="macroGone")setRaw("embed","Former host");
    else if(event==="twinOne")setRaw("embed",EMBED+" and text");
    else if(event==="beside"){
      hostRaw="Changed note "+EMBED;
      await applyGraphChange({path:"pages/Host.md",name:"Host",kind:"page",created:false,removed:false});
      await vi.waitFor(()=>expect(node("embed").raw).toBe(hostRaw));
    }
    else if(name==="Host"){
      if(event==="scroll"){
        const section=cell()!.closest("[data-outline-window]")!;
        revealOutlineBlock("b1998",host);
        for(const notify of [...watchers.get(section)??[]]) notify([{target:section,isIntersecting:false} as IntersectionObserverEntry],{} as IntersectionObserver);
        expect(cell()).toBeNull();
        revealOutlineBlock("group",host);
      }else{
        setCollapsed("group",true);expect(cell()).toBeNull();
        if(event==="embedGoneFold")setRaw("embed","Former host");
        setCollapsed("group",false);
      }
    }
    if(["max","restore","hide"].includes(event)){
      expect(togglePaneMaximize(event==="hide"?pane:"main")).toBe(true);
      if(event==="restore"){await ready(cell,host);expect(togglePaneMaximize("main")).toBe(true);}
    }
    if(event==="closeOther")expect(closePane(pane)).toBe(true);
    if(event.startsWith("split"))expect(splitPane("main","row",{focusNew:event==="split"})).toBeTruthy();
    if(event==="moveTab")expect(moveActiveTabToPane("main",pane)).toBe(true);
    if(event==="background")main.openInNewTab(route("Other"),false);
    if(event.endsWith("Leave")||event==="immediate")main.replaceActiveRoute(route("Other"));
    if(event==="inside"){
      host.querySelector<HTMLElement>(".page-title")!.dispatchEvent(new MouseEvent("dblclick",{bubbles:true}));
      await tick();
      const input=host.querySelector<HTMLInputElement>(".page-title-input")!;
      input.value="Fresh";input.dispatchEvent(new InputEvent("input",{bubbles:true}));input.dispatchEvent(new FocusEvent("blur"));
    }
    if(event==="outside"){fresh=true;await applyGraphChange({path,name:"Fresh",kind:"page",created:false,removed:false});}
    if(["inside","outside"].includes(event))await vi.waitFor(()=>expect(main.route()).toMatchObject({name:"Fresh"}));
    if(event==="inside"){
      await ready(()=>host.querySelector('.sheet-cell[data-row="1"][data-col="1"]'),host);
      const live=position(),highlight=!!host.querySelector(".sheet-cell-selected");
      const handled=send(window,"Delete");await tick();
      expect({live,highlight,handled,value:host.querySelector('.sheet-cell[data-row="1"][data-col="1"]')?.textContent?.replace("⋮",""),end:position(),editor:!!editingId(),route:"Fresh"}).toEqual(outcomes[event]);
      return;
    }
    if(event!=="immediate"){
      await tick();
      if(["hide","cardCollapsed","cardReopenedClosed","embedGoneFold","inlineGone","macroGone","selfFoldGone","cardGone"].includes(event)||event.endsWith("Leave"))expect(cell()).toBeNull();
      else await ready(cell,host);
    }
    const live=position(),highlight=!!cell()?.classList.contains("sheet-cell-selected");
    let handled:boolean;
    if(event.startsWith("shift"))handled=!document.body.dispatchEvent(new KeyboardEvent("keydown",{bubbles:true,cancelable:true,shiftKey:true,key:"Arrow"+event.slice(5)}));
    else handled=send(window,event==="tabTab"?"Tab":event==="unfoldArrow"?"ArrowRight":event.startsWith("insert")?"Enter":"Delete");
    await tick();
    expect({live,highlight,handled,value:grid(),end:position(),editor:!!editingId(),route:(main.route() as any).name}).toEqual(outcomes[event]);
  }finally{
    stop();off();host.remove();setRightSidebar([]);applySidebarSession({right:false,items:[]});
    setGraphMeta(null);exitPaneSelect();endEdit("blur");setCellSel(null);clearSelection();resetStore();resetPaneLayoutToSingle();main.resetTabsToJournals();resetSharedQueryResultsForTests();vi.restoreAllMocks();vi.unstubAllGlobals();
  }
});

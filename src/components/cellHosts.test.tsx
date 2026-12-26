import { readNow } from "../tests/shownNow.test.support";
import { expect,it,vi,afterEach } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { mainPaneRouter as router } from "../navigation/router";
import { revealOutlineBlock } from "../navigation/outlineViewport";
import { installKeybindings } from "../actions/keybindings";
import { PageView } from "../render/Page";
import { cellSel } from "../actions";
import { cellForBlockId, setCellSel } from "../sheet/selection";
import { SheetTable } from "../sheet/SheetTable";
import { SheetBoard } from "../sheet/SheetBoard";
import { resetStore, node } from "../document";
import { ResultsTicket } from "../document/queryResultsEpoch";
const stops:(()=>void)[]=[];
afterEach(()=>{for(const stop of stops.splice(0).reverse()) stop();setCellSel(null);resetStore();router.resetTabsToJournals();vi.restoreAllMocks();vi.unstubAllGlobals();document.body.replaceChildren();});
const block=(id:string,raw:string,children:any[]=[])=>({id,raw,children,collapsed:false});
const route=(name:string)=>({name,kind:"page",pageKind:"page"} as const);
async function mount(long=false){
  const grid={...block("grid","Grid\ntine.view:: grid",[block("r","",[block("alpha","Alpha")])]),properties:[["tine.view","grid"] as [string,string]]};
  const page=(name:string)=>({id:"pages/"+name+".md",name,title:name,kind:"page" as const,pre_block:null,blocks:
    name==="Other"?[block("other","Destination")]:long?[grid,...Array.from({length:1999},(_,i)=>block("b"+i,"Row "+i))]:
    [block("host","Query host"),block("z","Zulu"),block("a","Alpha")]});
  vi.spyOn(backend(),"getPage").mockImplementation(async n=>page(n));
  vi.spyOn(backend(),"getPageByPath").mockImplementation(async p=>page(p.slice(6,-3)));
  stops.push(installKeybindings());
  router.replaceActiveRoute(route("Cold"));
  const host=document.createElement("div"); document.body.append(host);
  stops.push(render(()=><PageView/>,host));
  await vi.waitFor(()=>expect(host.querySelector(long?".sheet-cell":'[data-block-id="host"]')).toBeTruthy());
  return host;
}
it.each(["table","board"])("a query %s may redraw, its route ends the selection",async face=>{
  const host=await mount();
  const view=document.createElement("div");document.body.append(view);
  const groups=[{page:"Cold",kind:"page" as const,blocks:[block("z","Zulu"),block("a","Alpha")], ...readNow()}];
  ResultsTicket.capture().adopt(groups);
  const off=render(()=>face==="table"?<SheetTable ownerId="host" rowSource="query" groups={groups}/>:<SheetBoard ownerId="host" rowSource="query" groupBy="state" groups={groups}/>,view);
  stops.push(off);
  const point=cellForBlockId("z","main");
  expect(point).toBeTruthy();
  setCellSel(point!);
  expect(cellSel()).toBeTruthy();
  if(face==="table"){
    view.querySelector<HTMLElement>(".sheet-title-header")!.click();
    expect(cellSel()).toMatchObject({row:1});
  }
  off();
  expect(cellSel()).toBeTruthy();
  document.body.dispatchEvent(new KeyboardEvent("keydown",{key:"Delete",bubbles:true,cancelable:true}));
  expect(node("z").raw).toBe("Zulu");
  expect(node("a").raw).toBe("Alpha");
  expect(node("host").raw).toBe("Query host");
  router.replaceActiveRoute(route("Other"));
  await vi.waitFor(()=>expect(host.textContent).toContain("Destination"));
  expect(cellSel()).toBeNull();
});
it("selection survives an outline scrolling away and ends on navigation",async()=>{
  const watchers=new Map<Element,Set<IntersectionObserverCallback>>();
  vi.stubGlobal("IntersectionObserver",class {
    constructor(private callback:IntersectionObserverCallback){}
    observe(el:Element){if(!watchers.has(el))watchers.set(el,new Set());watchers.get(el)!.add(this.callback);}
    unobserve(el:Element){watchers.get(el)?.delete(this.callback);}
    disconnect(){for(const set of watchers.values())set.delete(this.callback);}
  });
  const host=await mount(true);
  const cell=host.querySelector<HTMLElement>(".sheet-cell")!;
  cell.dispatchEvent(new MouseEvent("pointerdown",{button:0,shiftKey:true,bubbles:true,cancelable:true}));
  expect(cellSel()).toMatchObject({gridId:"grid"});
  const section=cell.closest("[data-outline-window]")!;
  revealOutlineBlock("b1998",host);
  for(const notify of [...watchers.get(section)??[]]) notify([{target:section,isIntersecting:false} as IntersectionObserverEntry],{} as IntersectionObserver);
  expect(host.querySelector(".sheet-cell")).toBeNull();
  expect(cellSel()).toMatchObject({gridId:"grid"});
  router.replaceActiveRoute(route("Other"));
  document.body.dispatchEvent(new KeyboardEvent("keydown",{key:"Delete",bubbles:true,cancelable:true}));
  expect(node("alpha").raw).toBe("Alpha");
});

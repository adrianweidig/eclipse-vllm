"""Offline desktop UI smoke test. All IPC calls are synthetic fixtures.

Run with Playwright for Python. Pass --screenshots to refresh README captures.
No access to a real GPU, model, credential, SSH host or account is required.
"""

import argparse
import mimetypes
from pathlib import Path

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / "ui"
MOCK = r"""
window.calls = [];
window.fake = {lib:null, screen:'demo', active:false};
window.__TAURI__ = { window:{getCurrentWindow:()=>({minimize:()=>{},startDragging:()=>{}})},core:{
  async invoke(k,args) {
    window.calls.push(k);
    if(k==='read_library')return {os:'windows',arch:'arm64',version:'0.5.1',library:fake.lib,...fake.flags};
    if(k==='app_update') {
      (fake.updates ||= []).push(args.operation)
      fake.mode=args.mode||fake.mode||'automatic'
      return {supported:true,mode:fake.mode,current:'0.5.1',staged:args.operation==='check'?'0.5.2':null}
    }
    if(k==='companion_update'){
      const state=fake.client
      if(!state)return null
      const op=args.operation
      ;(fake.clientOps||=[]).push(op)
      if(op==='enable'||op==='disable') state.auto=op==='enable'
      if(op==='check') Object.assign(state,{latest:'4.5.0',available:true,status:'available'})
      if(op==='apply'){
        if(state.blocked || !state.available) throw 'deferred'
        Object.assign(state,{current:state.latest,available:false,status:'installed'})
      }
      return structuredClone(state)
    }
    if(k==='decision_operation'){
      const req=args.request
      const state=fake.decisions||={selected:null,active:null,clef:'off'}
      if(req.operation!=='status') {
        (fake.decisionActions||=[]).push(structuredClone(req))
        state.reconnecting=false
        state.issue=null
        if(req.operation==='use'||req.operation==='start'){
          Object.assign(state,{active:req.id,selected:req.id,expiresAt:Math.floor(Date.now()/1000)+45,started:req.operation==='start'})
          if(req.id==='clef-flash') state.clef='ready'
        }else{
          if(req.operation==='stop'&&req.id==='clef-flash')state.clef='off'
          Object.assign(state,{active:null,selected:null,expiresAt:0,started:false})
        }
      }
      return structuredClone(state)
    }
    if(k==='begin_discovery'){fake.proposal=args;return "test-session"}
    if(k==='read_discovery')return fake.reply||null;
    if(k==='end_discovery')return;
    if(k==='screens') return {list:[{key:'demo',width:3840,height:2160,scale:150}],monitor:'demo',position:.5};
    if(k==='layout') {window.lastSize=args;return}
    if(k==='save_library'){fake.lib=structuredClone(args.library);return}
    if(k==='targets')return {distros:['Ubuntu-24.04'],aliases:['spark-lab']};
    if(k==='setup_brief')return 'Example setup plan for a test host';
    if(k==='assistant_status')return {installed:true,signedIn:true};
    if(k==='assistant_open')return;
    if(k==='operate') {
      if(args.action==='list')return {services:[{name:'vllm.service',phase:'exited'}]};
      if(args.action==='stop'){fake.active=false;return {}}
      if(args.action==='start'){fake.active=true;return {}}
      if(fake.external && args.profile.kind==='ssh')
        return {container:'absent', state:'ready', models:['org/model']};
      if(args.profile.controller)return {state:fake.active?'ready':'offline',container:fake.active?'running':'exited',models:fake.active?['org/test']:[]};
      if(args.profile.kind==='endpoint')return {state:'ready',models:['<img src=x onerror=alert(1)>'],version:'0.35.0'};
      return fake.active?
        {container:'running',state:'ready',version:'0.35.0',gpu:72,active:3,waiting:1,cache:.46,arch:'aarch64',
         models:['Qwen/Qwen3-4B'],cached:['Qwen/Qwen3-4B','Qwen/Qwen3-0.6B','mistralai/Mistral-7B-Instruct-v0.3']}:
        {container:'absent',state:'offline',docker:true,models:[],cached:['Qwen/Qwen3-4B']};
    }
    throw Error(k)
  }
}}
"""


def serve(route):
    name = route.request.url.split("/")[-1] or "index.html"
    path = UI / name
    if (
        not route.request.url.startswith("https://eclipse.test/")
        or path.parent != UI
        or not path.is_file()
    ):
        route.abort()
        return
    content_type = "text/javascript" if name.endswith(".mjs") else mimetypes.guess_type(name)[0]
    route.fulfill(path=path, content_type=content_type)


def smoke(lang, browser, shots):
    page = browser.new_page(viewport={"width": 950, "height": 738}, locale=lang)
    page.set_default_timeout(3500)
    page.route("**/*", serve)
    page.add_init_script(MOCK)
    errors = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    page.on("console", lambda m: print(m.text[:160]) if m.type == "error" else None)

    def act(key):
        page.locator(f'button[data-act="{key}"]:visible').first.click()

    def snap(key):
        if shots:
            (ROOT / "assets").mkdir(exist_ok=True)
            page.mouse.move(1, 1)
            page.screenshot(path=ROOT / "assets" / (key + ".png"), animations="disabled")

    page.goto("https://eclipse.test/")
    page.wait_for_selector(".welcome")
    snap("setup")
    page.locator("[data-value=ssh]").click()
    act("continue")
    act("detect")
    assert page.locator("input[name=target]").input_value() == "spark-lab"
    act("assistant")
    act("claude")
    act("checkCli")
    page.wait_for_selector("[data-act=setup]:enabled")
    act("setup")
    page.locator("dialog button[value=cancel]").click()
    assert "assistant_open" not in page.evaluate("calls")
    act("runtime")
    page.fill("[name=model]", "Qwen/Qwen3-4B")
    act("save")
    act("start")
    page.locator("dialog button[value=yes]").click()
    page.wait_for_selector(".good")
    snap("dashboard")
    assert page.locator(".model").count() == 3
    act("bar")
    width = page.evaluate("lastSize.width")
    page.set_viewport_size({"width": width, "height": 64})
    page.wait_for_selector(".strip")
    assert page.locator(".strip").evaluate("el=>el.scrollWidth<=el.clientWidth")
    snap("bar")
    page.set_viewport_size({"width": 950, "height": 738})
    act("overview")
    act("stop")
    page.locator("dialog button[value=yes]").click()
    page.wait_for_selector("[data-act=start]")
    act("add")
    page.locator("[data-value=endpoint]").click()
    act("continue")
    assert page.locator("input[name=controller]:checked").count() == 0
    assert not page.locator("#settings").evaluate("el=>el.checkValidity()")
    page.check("input[name=controller][value=api]")
    page.fill("[name=token]", "example-before-url-edit")
    page.fill("[name=url]", "https://inference.example.org")
    assert page.input_value("[name=token]") == ""
    page.fill("[name=token]", "example-memory-only")
    act("save")
    # This fixture advertises only an HTML fragment. A responding API
    # without a valid model ID must never earn the green ready badge.
    expected = "ID unklar" if lang == "de-DE" else "ID unknown"
    page.locator(".modelStatus .pill").filter(has_text=expected).wait_for()
    assert not page.locator(".modelStatus .pill.good").count()
    assert "example-memory-only" not in page.evaluate("JSON.stringify(fake.lib)")
    assert not page.locator(".inventory img,.statusHero img,.model img").count()
    assert page.locator("[data-act=stop], [data-act=start]").count() == 0
    act("connection")
    assert page.is_checked("input[name=controller][value=api]")
    page.check("input[name=controller][value=ssh]")
    page.select_option("[name=serviceType]", "user")
    page.fill("[name=target]", "spark-lab")
    act("findServices")
    page.fill("[name=target]", "other-lab")
    assert page.locator("[data-act=pickService]").count() == 0
    page.fill("[name=target]", "spark-lab")
    act("findServices")
    act("pickService")
    assert page.locator("[data-act=save]").evaluate("el=>el.getBoundingClientRect().bottom<=innerHeight")
    snap("link-service")
    act("save")
    assert "vllm.service" in page.locator(".note").inner_text()
    act("start")
    page.locator("dialog button[value=yes]").click()
    act("restart")
    page.locator("dialog button[value=cancel]").click()
    act("services")
    act("scanFleet")
    assert page.locator(".serviceRow").count() == 2
    snap("services")
    # A running external server on a managed port can be linked separately.
    page.evaluate("window.fake.external = true")
    act("pickProfile")
    act("attach")
    assert page.input_value("[name=url]") == ""
    assert page.is_checked("[name=controller][value=ssh]")
    assert page.input_value("[name=target]") == "spark-lab"
    assert page.evaluate("fake.lib.profiles.length") == 2
    assert not errors, errors
    page.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--screenshots", action="store_true")
    args = parser.parse_args()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True)
        for locale in ("en-US", "de-DE"):
            smoke(locale, browser, args.screenshots and locale == "en-US")
            print(locale, "UI OK")
        browser.close()

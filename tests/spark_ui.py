"""Exercise the same desktop UI with synthetic N1X telemetry. No external I/O."""

import argparse

from playwright.sync_api import sync_playwright
from ui_smoke import MOCK, ROOT, serve

DEVICE = r"""
const fallback = __TAURI__.core.invoke;
const gib = 2 ** 30, delta = {};
const base = {
    desired:"on", profile:"normal", state:"ready", variant:"mistral-5-nano",
    qwen_variant:"nvfp4-256k",model:"mistral-5-nano",active:2,queued:0,cache_usage:0.14,
    chat_ready:true,decision_ready:true,ready:true,keep_display:true,
    settings:{context_window:262144,with_decision:true,vision:true,acceleration:"mtp3",ssd_offload:true,max_num_seqs:2,reasoning_effort:"high"},
    model_options:{"nvfp4-256k":{ssd_offload:true,with_decision:true}},
};
window.demo={...base};
fake.sky={source:'managed',enabled:true,onDemand:true,motionUsesDecision:true,
    decision:{model:'Cloudflare/clef-flash',protocol:'systemone',service:'unreachable'},
    grounding:{model:'eschatialabs/Deixis-4B',protocol:'openai',service:'unreachable'},
    planner:{model:'Qwen/Qwen2.5-VL-32B-Instruct',protocol:'openai',service:'timeout'},
    otherProfiles:['vllm-sr/d3-flash'],schedule:{parallel:8,limit:16,stagger:50,target:780}};
window.historyActions=[];
__TAURI__.event={listen:(name,fn)=>{delta[name]=fn}};
window.signal=payload=>delta['eclipse-tray']({payload});
__TAURI__.core.invoke=async (k,args)=>{
    if(k==='read_library')return {...await fallback(k,args),sparkInstalled:!window.fresh};
    if(k==='device_info')return {n1x:true,installed_bytes:128*gib,ram_bytes:54.5*gib,ram_used_bytes:32.7*gib,
      gpu_live:{load:72,temperature:66,sm_mhz:2100,pstate:0},
      gpu_segments:{dedicated_bytes:72*gib,dedicated_used_bytes:68.5*gib,shared_bytes:27.2*gib,shared_used_bytes:3.4*gib}};
    if(k==='tray_update'||k==='load_power')return true;
    if(k==='bar_menu'){fake.barMenu=args.options;return}
    if(k==='spark_preferences')return {position:.6,screen:'demo',pinned:true,transparency:25,compact:true,minimized:false,hidden:[]};
    if(k==='spark_operation'){
      historyActions.push(args);
      if(args.action==='trial'){
        if(args.trial.kind==='chat'){
          delta['eclipse-delta']({payload:'First'});
          return {text:'First words',ttft_ms:275,elapsed_ms:2250}
        }
        return {probabilities:[0.02,0.98],choice_index:1,elapsed_ms:61,input_tokens:67,score:0.98};
      }
      if(args.action==='save')demo.model_options[args.variant]=args.settings;
      if(args.action==='prepare')demo.prepared={[args.variant]:true,'nemotron-decision':true};
      if(args.action==='gaming')demo.profile='gaming';
      if(args.action==='normal')demo.profile='normal';
      if(args.action==='stop')Object.assign(demo,{desired:'off',state:'off',ready:false,chat_ready:false,decision_ready:false,active:0});
      if(args.action==='toggle-display')demo.keep_display=!demo.keep_display;
      return structuredClone(demo);
    }
    return fallback(k,args);
};
"""


def smoke(lang, browser, directory, fresh=False):
    page = browser.new_page(viewport={"width": 950, "height": 738}, locale=lang)
    page.set_default_timeout(3900)
    page.route("**/*", serve)
    page.add_init_script(
        MOCK + DEVICE + ("window.fresh=true;demo={state:'off',desired:'off'};" if fresh else "")
    )
    errors = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))

    def act(key, suffix=""):
        page.locator(f'button[data-act="{key}"]{suffix}:visible').first.click()

    def snap(key):
        if directory:
            page.mouse.move(1, 1)
            directory.mkdir(exist_ok=True, parents=True)
            page.screenshot(path=directory / (key + ".png"), animations="disabled")

    def fit(selector="main"):
        sizes = page.locator(selector).evaluate(
            "el=>[el.clientWidth,el.scrollWidth,el.clientHeight,el.scrollHeight]"
        )
        assert sizes[1] <= sizes[0] + 1 and sizes[3] <= sizes[2] + 2, (selector, sizes)

    def bar():
        act("bar")
        width = page.evaluate("lastSize.width")
        dense = page.evaluate("lastSize.compact")
        assert dense == page.evaluate("fake.lib.sparkBar.compact")
        page.set_viewport_size({"width": width, "height": 56 if dense else 64})
        page.wait_for_selector(".spStrip")
        assert page.evaluate("getComputedStyle(document.querySelector('#app')).opacity === '0.75'")
        assert page.evaluate("getComputedStyle(document.documentElement).backgroundColor === 'rgba(0, 0, 0, 0)'")
        fit(".spStrip")
        return width

    def expand(action):
        page.set_viewport_size({"width": 950, "height": 738})
        act(action)

    try:
        page.goto("https://eclipse.test/")
        page.wait_for_selector(".spWelcome.selected")
        act("continue")
        page.wait_for_selector(".spConnection")
        if fresh:
            act("detect")
            assert page.input_value("[name=target]") == "Ubuntu-24.04"
            act("save")
            act("sp-play", '[data-value="qwen4"]')
            page.locator("dialog button[value=cancel]").click()
            assert not page.evaluate("historyActions.some(a=>a.action==='prepare')")
            act("sp-prepare")
            page.locator("dialog button[value=yes]").click()
            page.wait_for_selector("[data-act=sp-start]")
            assert not page.evaluate("historyActions.some(a=>a.action==='start')")
            assert not errors, errors
            return
        snap("spark-connection")
        fit()
        act("save")
        page.wait_for_selector(".spCard.isOn")
        assert page.evaluate("fake.lib.sparkBar.transparency===25&&fake.lib.monitor==='demo'")
        assert page.evaluate("!JSON.stringify(fake.lib).includes('gpu_live')")
        snap("spark")
        fit()
        assert page.locator(".spCard.isOn").count() == 2
        assert page.locator(".skyCard .confirmed").count() == 0
        assert "SkyUse" in page.locator(".spCard.c2 small").inner_text()
        act("skyuse")
        page.evaluate("delete fake.sky.motionUsesDecision;fake.sky.motionOnVision=true;fake.sky.decision.service='ready'")
        act("sky-refresh")
        page.wait_for_selector(".skyTag.confirmed")
        assert ("BILD + TEXT" if lang=="de-DE" else "VISION + TEXT") in page.locator(".skyDetail").inner_text()
        fit()
        assert "780 ms" in page.locator(".skyDetail").inner_text()
        assert "vllm-sr/d3-flash" in page.locator(".skyDetail").inner_text()
        snap("skyuse")
        page.evaluate("delete fake.sky.motionOnVision;fake.sky.motionUsesDecision=true;fake.sky.decision.service='unreachable'")
        act("sky-refresh")
        page.wait_for_selector(".skyTag.confirmed", state="detached")
        act("overview")
        assert "KV 14%" in page.locator(".spHeroStats").inner_text()
        width = bar()
        assert page.locator(".spSlot").count() == 3
        assert page.locator(".skyChip").count() == 1
        assert page.locator(".skyChip.confirmed").count() == 0
        assert page.locator(".roleRail.decision strong").all_text_contents() == ["NVIDIA","Clef Flash"]
        assert "SkyUse" in page.locator('.spSlot.c2 [data-act="sp-model"]').get_attribute("title")
        assert page.locator(".roleRail.chat strong").all_text_contents() == ["Qwen 4","Mistral 5 Nano"]
        assert page.locator("nav [data-act=skyuse]").count() == 0
        assert page.locator(".spSlot strong,.spSlot small").evaluate_all(
            "els=>els.every(e=>e.scrollWidth<=e.clientWidth+1)"
        )
        snap("spark-bar")
        page.locator(".skyChip").click(button="right")
        assert page.evaluate("fake.barMenu.transparency===25 && fake.barMenu.spark")
        assert page.evaluate("fake.barMenu.items.some(([k,v])=>k==='skyuse' && v.includes('Clef'))")
        page.evaluate("signal('fade:40')")
        page.wait_for_function("getComputedStyle(document.querySelector('#app')).opacity === '0.6'")
        page.evaluate("signal('visible:skyuse')")
        page.wait_for_selector(".skyChip",state="detached")
        assert page.evaluate("lastSize.passive && lastSize.bar")
        page.evaluate("signal('visible:skyuse')")
        page.wait_for_selector(".skyChip")
        page.evaluate("signal('pinned')")
        assert page.evaluate("!lastSize.pinned && !lastSize.passive")
        page.evaluate("signal('pinned')")
        page.evaluate("signal('fade:25')")
        assert not page.evaluate("historyActions.some(a=>['start','stop','save'].includes(a.action))")
        expand("appearance")
        assert page.evaluate("getComputedStyle(document.querySelector('#app')).opacity === '1'")
        snap("spark-appearance")
        fit()
        act("sp-minimal")
        assert bar() < width and page.locator(".spSlot").count() == 0
        assert page.locator(".skyChip").count() == 0
        expand("appearance")
        act("sp-all")
        page.uncheck("[data-pref=compact]")
        assert bar() > width
        expand("overview")
        act("sp-model", '[data-value="mistral-5-nano"]')
        snap("spark-model")
        fit()
        before = page.locator(".spEstimate strong").inner_text()
        act("sp-option", '[data-field="ssd_offload"][data-value=false]')
        assert page.locator(".spEstimate strong").inner_text() != before
        assert page.locator("[data-act=sp-save]").is_disabled()
        act("sp-model", '[data-value="qwen4"]')
        act("sp-option", '[data-field="context_window"][data-value="1048576"]')
        assert page.locator("[data-field=mtp]").count() == 2
        snap("spark-qwen")
        act("sp-save")
        assert page.evaluate(
            "historyActions.some(a=>a.action==='save'&&a.variant==='nvfp4'&&a.settings.mtp===1)"
        )
        page.evaluate("document.getElementById('notice').hidden=true")
        act("sp-start")
        page.locator("dialog button[value=cancel]").click()
        act("overview")
        act("catalog")
        assert page.locator(".catalogGroup.decision .catalogRow").count()==2
        assert page.locator(".catalogGroup.chat .catalogRow").count()==2
        assert page.locator("#notice.error:visible").count() == 0
        fit()
        snap("catalog-local")
        act("catalog-spark", '[data-value="nemotron-decision"]')
        page.wait_for_selector(".spDecision")
        assert "SkyUse" in page.locator(".spDecision").inner_text()
        fit()
        act("overview")
        act("sp-play", '[data-value="nemotron-decision"]')
        page.wait_for_selector("[data-trial=options]")
        page.fill("[data-trial=options]", "Moon\nSun")
        act("sp-send")
        page.wait_for_function("document.querySelector('#spOutput')?.value.includes('Sun')")
        page.locator("[data-act=sp-trial-kind]").nth(1).click()
        assert page.input_value("[data-trial=options]").count("\n") == 1
        snap("spark-decision")
        fit()
        act("overview")
        act("sp-play", '[data-value="mistral-5-nano"]')
        act("sp-send")
        page.wait_for_function("document.querySelector('#spOutput')?.value==='First words'")
        assert "275 ms" in page.locator(".spResult").inner_text()
        page.evaluate("signal('profiles')")
        page.wait_for_selector(".spEditor")
        page.evaluate("signal('bar')")
        page.wait_for_selector(".spStrip")
        assert page.evaluate("lastSize.bar")
        act("overview")
        act("sp-access")
        act("sp-copy-key")
        page.locator("dialog button[value=cancel]").click()
        assert not page.evaluate(
            "historyActions.some(a=>['start','stop','copy-key'].includes(a.action))"
        )
        act("overview")
        act("sp-stop")
        page.locator("dialog button[value=yes]").click()
        page.wait_for_selector(".spCard.isOn", state="detached")
        assert page.evaluate("historyActions.filter(a=>a.action==='stop').length===1")
        assert not errors, errors
    except Exception:
        if directory:
            snap("failure")
        print("UI errors:", errors)
        raise
    finally:
        page.close()


if __name__ == "__main__":
    from pathlib import Path

    parser = argparse.ArgumentParser()
    parser.add_argument("--screenshots", nargs="?", const=ROOT / "assets", type=Path)
    args = parser.parse_args()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True)
        for locale in ("en-US", "de-DE"):
            destination = (
                args.screenshots
                if locale == "en-US" or args.screenshots != ROOT / "assets"
                else None
            )
            if destination and locale == "de-DE":
                destination = destination / "de"
            smoke(locale, browser, destination)
            smoke(locale, browser, None, fresh=True)
            print(locale, "N1X integration and fresh setup OK")
        browser.close()

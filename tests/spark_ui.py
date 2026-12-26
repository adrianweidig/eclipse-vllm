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
fake.decisions={selected:null,active:null,clef:'off',expiresAt:0};
window.historyActions=[];
fake.windowActions=[];
const nativeWindow=__TAURI__.window.getCurrentWindow()
__TAURI__.window.getCurrentWindow=()=>({
    ...nativeWindow,
    hide:async()=>{if(fake.hideFails)throw Error('hide failed');fake.windowActions.push('hide')},
    minimize:async()=>{fake.windowActions.push('minimize')},
})
__TAURI__.event={listen:(name,fn)=>{delta[name]=fn}};
window.signal=payload=>delta['eclipse-tray']({payload});
__TAURI__.core.invoke=async (k,args)=>{
    if(k==='read_library')return {...await fallback(k,args),sparkInstalled:!window.fresh};
    if(k==='device_info')return {n1x:true,installed_bytes:128*gib,ram_bytes:54.5*gib,ram_used_bytes:32.7*gib,
      gpu_live:{load:72,temperature:66,sm_mhz:2100,pstate:0},
      gpu_segments:{dedicated_bytes:72*gib,dedicated_used_bytes:68.5*gib,shared_bytes:27.2*gib,shared_used_bytes:3.4*gib}};
    if(k==='tray_update')return !fake.noTray;
    if(k==='load_power')return true;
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
      if(['stop','gaming'].includes(args.action) && ['clef-flash','nemotron-decision'].includes(fake.decisions.selected)){
        fake.decisions={selected:null,active:null,clef:'off',expiresAt:0,started:false,clefOwned:false}
      }
      if(args.action==='stop')Object.assign(demo,{desired:'off',state:'off',ready:false,chat_ready:false,decision_ready:false,active:0});
      if(args.action==='toggle-display')demo.keep_display=!demo.keep_display;
      return structuredClone(demo);
    }
    return fallback(k,args);
};
"""


def check_close_to_tray(page):
    window_close = page.locator("header button.close")
    assert window_close.get_attribute("data-act") == "hide"
    before = page.evaluate("[fake.decisions.active, fake.decisionActions?.length || 0]")
    window_close.click()
    page.wait_for_function("fake.windowActions.length === 1")
    page.evaluate("fake.noTray = true")
    window_close.click()
    page.wait_for_function("fake.windowActions.length === 2")
    page.evaluate("fake.noTray = false; fake.hideFails = true")
    window_close.click()
    page.wait_for_function("fake.windowActions.length === 3")
    page.evaluate("fake.hideFails = false")
    assert page.evaluate("fake.windowActions") == ["hide", "minimize", "minimize"]
    assert not page.evaluate("calls.includes('quit')")
    assert page.evaluate("[fake.decisions.active, fake.decisionActions?.length || 0]") == before


def check_appearance(page, lang):
    """Catch internal collisions even when the outer window has no overflow."""
    selector = page.locator('.visibilityGroup input[data-pref="decisions"]')
    assert selector.count() == 1
    title = "Modellauswahl" if lang == "de-DE" else "Model selector"
    assert selector.evaluate("el => el.labels[0].textContent.trim()") == title
    assert "DISPLAY" not in page.locator("[name=monitor] option:checked").inner_text()
    original = page.viewport_size
    for width in (original["width"], 568):
        page.set_viewport_size({"width": width, "height": original["height"]})
        layout = page.evaluate("""() => {
          const label = document.querySelector('.visibilityGroup .spCheck span')
          const original = label.textContent
          label.textContent = 'A'.repeat(80)
          const issues = []
          for (const group of document.querySelectorAll('.visibilityGroup')) {
            const title = group.querySelector('strong')
            const text = document.createRange()
            text.selectNodeContents(title)
            const rect = text.getBoundingClientRect()
            const first = group.querySelector('input').getBoundingClientRect()
            if (rect.right + 8 > first.left && rect.bottom + 4 > first.top)
              issues.push('collision: ' + title.textContent)
            for (const el of [group, title, ...group.querySelectorAll('label, label span')])
              if (el.scrollWidth > el.clientWidth + 1) issues.push('overflow: ' + title.textContent)
          }
          label.textContent = original
          return issues
        }""")
        assert not layout, (width, layout)
    page.set_viewport_size(original)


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
        assert page.locator(".spCard.isOn").count() == 1
        assert page.locator(".decisionRow").count() == 2
        assert page.locator(".decisionRow.connected").count() == 0
        assert page.locator('[data-act="skyuse"]').count()==0
        # A stale ready host report must not override a paused client binding.
        page.evaluate("Object.assign(fake.decisions,{selected:'nemotron-decision',reconnecting:true,issue:'failed'})")
        act("decision-open", '[data-value="nemotron-decision"]')
        page.wait_for_selector(".decisionPanel [data-act=decision-disconnect]")
        assert ("Warte auf Dienst" if lang == "de-DE" else "Reconnecting") in page.locator(".decisionBadge").inner_text()
        assert not page.locator(".decisionSummary.connected").count()
        fit()
        act("decision-disconnect")
        page.locator("dialog button[value=yes]").click()
        page.wait_for_function("!fake.decisions.selected && fake.decisionActions?.length===1")
        assert page.evaluate("fake.decisionActions[0].operation === 'disconnect'")
        assert not page.evaluate("historyActions.some(a=>['start','stop'].includes(a.action))")
        act("decision-open", '[data-value="clef-flash"]')
        page.wait_for_selector(".decisionPanel")
        assert "System One" in page.locator(".decisionPanel").inner_text()
        assert "SkyUse" in page.locator(".decisionPanel").inner_text()
        assert page.locator('.decisionChoices button').count()==2
        assert page.evaluate("fake.decisionActions.length === 1")
        fit()
        act("decision-start")
        page.wait_for_selector(".decisionSummary.connected")
        assert page.evaluate("fake.decisionActions.at(-1).operation==='start' && fake.decisionActions.at(-1).id==='clef-flash'")
        snap("decisions")
        fit()
        act("decision-open", '[data-value="nemotron-decision"]')
        assert "Decide" in page.locator(".decisionPanel").inner_text()
        assert "Clef Flash" in page.locator(".decisionSummary").inner_text()
        act("decision-use")
        page.locator("dialog button[value=cancel]").click()
        assert page.evaluate("fake.decisions.active==='clef-flash'")
        act("overview")
        assert "KV 14%" in page.locator(".spHeroStats").inner_text()
        width = bar()
        assert page.locator(".spSlot").count() == 2
        assert page.locator(".decisionChip.confirmed").count()==1
        assert page.locator(".roleRail.decision strong").all_text_contents() == ["Clef Flash"]
        assert "SkyUse" in page.locator(".decisionChip small").inner_text()
        assert page.locator(".decisionChip small").evaluate("el=>el.scrollWidth<=el.clientWidth+1")
        assert page.locator(".roleRail.chat strong").all_text_contents() == ["Qwen 4","Mistral 5 Nano"]
        assert page.locator("nav [data-act=skyuse]").count() == 0
        assert page.locator(".spSlot strong,.spSlot small").evaluate_all(
            "els=>els.every(e=>e.scrollWidth<=e.clientWidth+1)"
        )
        assert not page.locator("#notice:visible").count()
        snap("spark-bar")
        page.locator(".decisionChip").click(button="right")
        assert page.evaluate("fake.barMenu.transparency===25 && fake.barMenu.spark")
        assert page.evaluate("fake.barMenu.items.some(([k,v])=>k==='decisions')")
        page.evaluate("signal('fade:40')")
        page.wait_for_function("getComputedStyle(document.querySelector('#app')).opacity === '0.6'")
        page.evaluate("signal('visible:decisions')")
        page.wait_for_selector(".decisionChip",state="detached")
        assert page.evaluate("lastSize.passive && lastSize.bar")
        page.evaluate("signal('visible:decisions')")
        page.wait_for_selector(".decisionChip")
        page.evaluate("signal('pinned')")
        assert page.evaluate("!lastSize.pinned && !lastSize.passive")
        page.evaluate("signal('pinned')")
        page.evaluate("signal('fade:25')")
        assert not page.evaluate("historyActions.some(a=>['start','stop','save'].includes(a.action))")
        expand("appearance")
        assert page.evaluate("getComputedStyle(document.querySelector('#app')).opacity === '1'")
        snap("spark-appearance")
        fit()
        check_close_to_tray(page)
        check_appearance(page, lang)
        act("sp-minimal")
        assert bar() < width and page.locator(".spSlot").count() == 0
        assert page.locator(".decisionChip").count() == 0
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
        assert page.locator(".catalogGroup.decision .decisionRow").count()==2
        assert page.locator(".catalogGroup.chat .catalogRow").count()==2
        assert page.locator("#notice.error:visible").count() == 0
        fit()
        snap("catalog-local")
        act("decision-open", '[data-value="nemotron-decision"]')
        act("decision-options")
        page.wait_for_selector(".spDecision")
        assert "SkyUse" not in page.locator(".spDecision").inner_text()
        fit()
        act("sp-trial")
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
        assert not page.locator(".decisionRow.connected").count()
        assert page.locator("[data-act=sp-stop]").is_disabled()
        # A separate, owned service still has a visible stop when chat is off.
        page.evaluate("Object.assign(fake.decisions,{selected:null,active:null,clefOwned:true,clef:'ready'})")
        act("decisions")
        act("decision-refresh")
        page.wait_for_selector(".decisionSummary:not(.connected)")
        act("overview")
        assert "Clef Flash" in page.locator(".spHero h2").inner_text()
        assert page.locator("[data-act=sp-stop]").is_enabled()
        act("sp-stop")
        assert "Clef Flash" in page.locator("dialog").inner_text()
        page.locator("dialog button[value=cancel]").click()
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

"""Headless UI checks. No external API, desktop or real account access."""
import argparse
from pathlib import Path

from playwright.sync_api import sync_playwright
from ui_smoke import MOCK, serve


def check(lang, browser, directory):
    page = browser.new_page(viewport={"width": 950, "height": 738}, locale=lang)
    page.set_default_timeout(3900)
    page.route("**/*", serve)
    page.add_init_script(
        MOCK + """
        fake.flags = {target:'assisted',assistant:'codex'};
        fake.client = {managed:true,current:'4.4.0',auto:true,status:'current'};
        fake.reply=null;
        const previous=__TAURI__.core.invoke
        fake.probes=[]
        __TAURI__.core.invoke=async (k,args)=>{
          if(k==='bar_menu'){fake.menu=args.options;return}
          if(k==='operate'){
            fake.probes.push([args.profile.id,args.action])
            return {state:'ready',models:args.profile.kind==='ssh'?['Qwen/Qwen3-4B']:(fake.served||['lab/router','lab/vision-v2'])}
          }
          return previous(k,args)
        }
        """
    )
    errors = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))

    def act(key):
        page.locator(f'button[data-act="{key}"]:visible').first.click()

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

    try:
        page.goto("https://eclipse.test/")
        page.wait_for_selector("[data-act=begin-connections]:enabled")
        assert "begin_discovery" not in page.evaluate("calls")
        assert page.evaluate("fake.updates") == ["startup"]
        act("discover-back")
        page.wait_for_selector(".welcome")
        snap("setup")
        act("assisted")
        page.wait_for_selector("[data-act=begin-connections]:enabled")
        page.fill("#connection-request", "Connect my DGX Spark and my vLLM API." if lang.startswith("en") else "Verbinde meinen DGX Spark und meine vLLM-API.")
        act("claude")
        page.wait_for_selector("[data-act=begin-connections]:enabled")
        assert "DGX" in page.input_value("#connection-request")
        fit()
        snap("assisted")
        act("begin-connections")
        page.locator("dialog button[value=cancel]").click()
        assert "begin_discovery" not in page.evaluate("calls")
        act("begin-connections")
        page.locator("dialog button[value=yes]").click()
        page.wait_for_selector(".connectionWait")
        assert page.evaluate("fake.proposal.agent") == "claude"
        assert not page.evaluate("fake.lib")
        page.evaluate("""fake.reply = [
            {kind:'ssh',name:'DGX Spark',target:'spark-lab',model:'Qwen/Qwen3-4B',port:8000,id:'1'},
            {kind:'endpoint',name:'Lab API',url:'https://gpu.example.org',target:'lab',controller:'ssh',serviceType:'user',service:'vllm.service',id:'2'}]""")
        act("read-connections")
        page.wait_for_selector(".connectionResult")
        assert page.locator(".connectionResult").count() == 2
        assert "vllm.service" in page.locator(".discoveryResults").inner_text()
        assert not page.evaluate("fake.lib")
        assert "operate" not in page.evaluate("calls")
        fit()
        snap("proposals")
        act("accept-connections")
        page.wait_for_selector("nav")
        assert page.evaluate("fake.lib.profiles.length") == 2
        before = page.evaluate("JSON.stringify(fake.lib)")
        act("updates")
        page.wait_for_selector("[data-act=select-updater][data-value=skyuse]")
        fit()
        if directory:
            page.wait_for_selector("#notice", state="hidden", timeout=5000)
        snap("updates")
        act("update-check")
        page.wait_for_selector("[data-act=update-apply]")
        fit()
        act("update-apply")
        page.locator("dialog button[value=cancel]").click()
        assert "apply" not in page.evaluate("fake.updates")
        page.locator("[data-act=update-policy][data-value=manual]").click()
        assert page.evaluate("fake.mode") == "manual"
        def channel(value):
            page.locator(f"[data-act=select-updater][data-value={value}]").click()
        channel("skyuse")
        assert page.locator('[role=switch]').get_attribute("aria-checked") == "true"
        fit()
        snap("skyuse-updates")
        act("companion-disable")
        assert not page.evaluate("fake.client.auto")
        act("companion-enable")
        assert page.evaluate("fake.client.auto")
        page.evaluate("fake.client.blocked=true")
        act("companion-check")
        assert page.locator("[data-act=companion-apply]").is_disabled()
        assert "apply" not in page.evaluate("fake.clientOps")
        fit()
        page.evaluate("fake.client.blocked=false")
        channel("eclipse")
        channel("skyuse")
        act("companion-apply")
        page.locator("dialog button[value=cancel]").click()
        assert "apply" not in page.evaluate("fake.clientOps")
        act("companion-apply")
        page.locator("dialog button[value=yes]").click()
        page.wait_for_selector('.spHero:has-text("4.5.0")')
        assert page.evaluate("fake.clientOps.filter(x=>x==='apply').length") == 1
        assert page.evaluate("fake.mode") == "manual"
        assert "apply" not in page.evaluate("fake.updates")
        assert page.evaluate("JSON.stringify(fake.lib)") == before
        act("add")
        act("assisted")
        page.wait_for_selector("[data-act=begin-connections]:enabled")
        act("begin-connections")
        page.locator("dialog button[value=yes]").click()
        # This second reply already exists. Verify auto-polling directly,
        # including a reply that arrives before the first frame is painted.
        page.wait_for_selector(".discoveryResults")
        assert page.locator("[data-act=accept-connections]").count() == 0
        act("cancel-connections")
        assert page.evaluate("JSON.stringify(fake.lib)") == before
        act("overview")
        act("catalog")
        act("catalog-check")
        page.wait_for_selector(".catalogRow.verified")
        page.wait_for_function("document.querySelectorAll('.catalogRow.verified').length===2")
        assert page.locator("#notice.error:visible").count() == 0
        assert page.evaluate("new Set(fake.probes.filter(([,a])=>a==='probe').map(([id])=>id)).size===2")
        page.locator('button[data-act=edit-card][data-value="2"]').first.click()
        page.select_option("#cardForm [name=model]",":manual")
        page.fill("#cardForm [name=customId]","lab/private-alias")
        assert page.locator("#cardForm [name=customId]").is_visible()
        page.select_option("#cardForm [name=role]","decision")
        page.select_option("#cardForm [name=model]","lab/vision-v2")
        assert page.locator("#cardForm [name=customId]").is_hidden()
        assert page.locator("[data-local-help]").is_visible()
        assert "N1X" not in page.locator("#cardForm").inner_text()
        assert page.locator("[name=decisionProtocol]").is_disabled()
        page.fill("#cardForm [name=alias]","Atlas Vision")
        page.check("#cardForm [name=pinned]")
        fit()
        snap("card-settings")
        page.locator("#cardForm button[type=submit]").click()
        page.wait_for_selector(".catalogGroup.decision .verified")
        assert "Atlas Vision" in page.locator(".catalogGroup.decision").inner_text()
        assert page.evaluate("fake.lib.cards[0].model==='lab/vision-v2'")
        assert page.evaluate("fake.lib.active==='1'")
        assert not page.evaluate("fake.probes.some(([,a])=>!['probe','discover'].includes(a))")
        fit()
        snap("catalog")
        act("bar")
        page.set_viewport_size({"width":page.evaluate("lastSize.width"),"height":56})
        page.wait_for_selector(".linkedSlot.confirmed")
        fit(".strip")
        snap("models-bar")
        page.locator(".focusModel").click(button="right")
        assert page.evaluate("!fake.menu.spark && fake.menu.items.some(([k])=>k==='showGpu')")
        act("use-profile")
        page.wait_for_function("fake.lib.active==='2'")
        assert "Atlas Vision" in page.locator(".focusModel").inner_text()
        assert page.evaluate("fake.lib.cards[0].pinned")
        assert page.locator("#notice.error:visible").count()==0
        page.set_viewport_size({"width":950,"height":738})
        act("overview")
        page.wait_for_selector(".modelStatus .pill.good")
        page.evaluate("fake.served=['lab/router']")
        act("discover")
        page.wait_for_selector(".modelStatus .pill:not(.good)")
        assert page.locator(".modelStatus .pill").inner_text() == ("Andere ID" if lang=="de-DE" else "Other ID")
        act("selectModel")
        assert page.input_value("#cardForm [name=model]")=="lab/router"
        assert page.evaluate("fake.lib.cards[0].model==='lab/vision-v2'")
        # A plain local API is independent of the N1X and needs no running client.
        act("catalog")
        act("add")
        page.locator("[data-value=endpoint]").click()
        act("continue")
        page.check("input[name=controller][value=api]")
        page.fill("[name=url]", "http://127.0.0.1:9411/v1")
        page.evaluate("fake.served=['lab/selector']")
        act("save")
        page.wait_for_selector(".modelStatus .pill.good")
        act("selectModel")
        page.select_option("#cardForm [name=model]", "lab/selector")
        page.select_option("#cardForm [name=role]", "decision")
        page.fill("#cardForm [name=alias]", "Atlas")
        page.select_option("[name=decisionProtocol]","systemone")
        page.check("[name=decisionImage]")
        page.check("[name=decisionMotion]")
        assert page.locator("[name=pinned]").is_hidden()
        page.select_option("[name=decisionProtocol]","decide")
        assert page.locator("[name=decisionImage]").is_disabled()
        assert not page.is_checked("[name=decisionImage]")
        page.select_option("[name=decisionProtocol]","systemone")
        page.check("[name=decisionImage]")
        fit()
        snap("decision-settings")
        page.check("[name=decisionAuth]")
        page.locator("#cardForm button[type=submit]").click()
        page.wait_for_selector(".catalogGroup.decision .decisionRow")
        assert page.locator(".decisionRow").count()==1
        assert page.evaluate("""fake.lib.cards.some(c=>c.model==='lab/selector'
            && c.decision?.protocol==='systemone' && c.decision.image && c.decision.motion)""")
        act("decision-open")
        assert page.locator(".decisionChoices button").count()==1
        assert page.locator(".decisionPanel").get_by_text("Atlas",exact=True).count()==1
        assert "SkyUse" in page.locator(".decisionPanel").inner_text()
        assert "SKYUSE_TRUSTED_DECISION" in page.locator(".decisionPanel").inner_text()
        assert page.locator(".decisionPanel code").inner_text()=="http://127.0.0.1:9411|lab/selector|systemone"
        assert not page.locator("[data-act=decision-start],[data-act=decision-stop]").count()
        assert not page.evaluate("fake.decisionActions?.length")
        act("decision-use")
        page.wait_for_selector(".decisionSummary.connected")
        assert page.evaluate("fake.decisionActions[0].operation==='use' && fake.decisionActions[0].id===fake.lib.active")
        fit()
        act("bar")
        page.set_viewport_size({"width":page.evaluate("lastSize.width"),"height":56})
        page.wait_for_selector(".decisionChip.confirmed")
        assert page.locator(".decisionChip").count()==1
        assert not page.locator(".focusModel").count()
        assert not page.locator(".strip [data-act=start],.strip [data-act=stop],.strip [data-act=discover]").count()
        assert page.locator(".strip [data-act=overview]").count()==1
        assert not page.locator("#notice:visible").count()
        fit(".strip")
        page.set_viewport_size({"width":950,"height":738})
        act("decisions")
        act("decision-disconnect")
        page.locator("dialog button[value=yes]").click()
        page.wait_for_selector(".decisionSummary.connected",state="detached")
        assert page.evaluate("fake.decisionActions.at(-1).operation==='disconnect' && !fake.decisions.active")
        # Refresh the displayed model while the unrelated SSH profile is open.
        page.evaluate("fake.localId = fake.lib.active")
        page.select_option("#active", "1")
        page.wait_for_function("fake.lib.active === '1'")
        page.wait_for_selector(".modelStatus .pill.good")
        act("decisions")
        page.evaluate("fake.probes=[]; fake.served=['lab/another']")
        act("decision-refresh")
        page.wait_for_function("fake.probes.some(([id,op])=>id===fake.localId && op==='probe')")
        expected = "Andere ID" if lang == "de-DE" else "Other ID"
        page.locator(".decisionPanel .decisionBadge").filter(has_text=expected).wait_for()
        assert page.evaluate("fake.lib.active==='1' && fake.decisionActions.length===2")
        assert not page.evaluate("fake.probes.some(([,a])=>!['probe','discover'].includes(a))")
        assert not errors, errors
    except Exception:
        snap("desktop-failure")
        print("UI errors:", errors)
        raise
    finally:
        page.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--screenshots", type=Path)
    args = parser.parse_args()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True)
        for locale in ("en-US", "de-DE"):
            dest = args.screenshots
            if dest and locale == "de-DE":
                dest = dest / "de"
            check(locale, browser, dest)
            print(locale, "assisted profiles, private settings and updates OK")
        browser.close()

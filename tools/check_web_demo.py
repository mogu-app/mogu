"""Optional offline smoke tests. Run with Google Chrome and Python Playwright."""
from pathlib import Path
import unittest
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright


SITE = Path(__file__).resolve().parents[1] / "site"
ORIGIN = "https://mogu.test"


def local_asset(route):
    # Exercise URL changes without opening a port or contacting the public site.
    path = urlsplit(route.request.url).path
    file = SITE / (path.lstrip("/") or "index.html")
    if file.parent == SITE and file.is_file():
        route.fulfill(path=file)
    else:
        route.abort()


class DemoTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        engine = sync_playwright().start()
        cls.addClassCleanup(engine.stop)
        cls.browser = engine.chromium.launch(channel="chrome")
        cls.addClassCleanup(cls.browser.close)

    def demo(self, width=1440, height=940, **options):
        page = self.browser.new_page(
            offline=True, reduced_motion="reduce", viewport={"width": width, "height": height},
            **options,
        )
        self.addCleanup(page.close)
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        self.addCleanup(self.assertEqual, errors, [])
        page.set_default_timeout(3000)
        page.route(ORIGIN + "/**", local_asset)
        page.goto(ORIGIN + "/?source=readme&lang=en#demo")
        return page

    def test_language_preserves_assignment_and_link(self):
        page = self.demo()
        link = page.locator("#permissions")
        row = '[data-issue="APP-28"]'
        self.assertTrue(link.get_attribute("href").endswith("/LINEAR.md#english"))
        description = page.locator('meta[name="description"]')
        english = description.get_attribute("content")
        team = page.locator("#team")
        team.select_option("APP")
        page.locator(".undated" + row).press("Enter")
        page.locator("#language").click()
        expect(page).to_have_url(ORIGIN + "/?source=readme&lang=ko#demo")
        expect(team).to_have_value("APP")
        self.assertTrue(link.get_attribute("href").endswith("/LINEAR.md"))
        self.assertNotEqual(description.get_attribute("content"), english)
        expect(page.locator(".due " + row)).to_contain_text("초대 메일")
        page.locator("#language").click()
        expect(page).to_have_url(ORIGIN + "/?source=readme&lang=en#demo")
        self.assertTrue(link.get_attribute("href").endswith("/LINEAR.md#english"))
        expect(description).to_have_attribute("content", english)
        expect(page.locator(".due " + row)).to_contain_text("Invite email")
        page.locator("#undo").press("Enter")
        expect(page.locator(".undated" + row)).to_be_visible()
        page.locator(".undated" + row).press("Enter")
        page.locator("#language").click()
        page.reload()
        expect(page.locator("html")).to_have_attribute("lang", "ko")
        expect(team).to_have_value("")
        expect(page.locator(".undated" + row)).to_be_visible()

    def test_escape_twice_preserves_draft_and_allows_reopening(self):
        page = self.demo()
        page.locator("#new-issue").click()
        title = page.locator("#compose-title")
        title.fill("Sample")
        page.keyboard.press("Escape")
        expect(page.locator("#compose-keep")).to_be_visible()
        page.keyboard.press("Escape")
        expect(title).to_be_focused()
        expect(title).to_have_value("Sample")
        page.keyboard.press("Escape")
        page.locator("#compose-discard").click()
        expect(page.locator("#composer")).to_have_count(0)
        page.locator("#new-issue").click()
        expect(title).to_be_visible()
        expect(title).to_have_value("")

    def test_holding_escape_only_closes_the_editor(self):
        page = self.demo()
        page.locator("#new-issue").click()
        page.keyboard.down("Escape")
        page.keyboard.down("Escape")
        page.keyboard.up("Escape")
        expect(page.locator("#composer")).to_have_count(0)
        expect(page.locator("#new-issue")).to_be_focused()

    def test_mouse_drag_on_touchscreen(self):
        page = self.demo(has_touch=True)
        self.assertTrue(page.evaluate("matchMedia('(any-pointer: coarse)').matches"))
        card = '[data-issue="APP-8"]'
        start = page.locator('[data-day="1"] ' + card)
        target = page.locator('[data-day="2"]')
        start.drag_to(target)
        expect(target.locator(card)).to_be_visible()
        page.locator("#undo").click()
        expect(start).to_be_visible()

    def test_touch_scroll_on_day_list(self):
        page = self.demo(390, 844, is_mobile=True, has_touch=True)
        page.locator('[data-day="24"] .more').tap()
        rows = page.locator(".due")
        rows.evaluate("e => e.scrollIntoView({block:'center'})")
        swipe(page, rows.locator(".summary").first)
        page.wait_for_function("document.querySelector('.due').scrollTop > 0")
        expect(rows.locator(".issue")).to_have_count(4)

    def test_touch_grip_moves_issue(self):
        page = self.demo(390, 844, is_mobile=True, has_touch=True)
        page.locator('[data-day="24"] .more').tap()
        page.locator("#demo").evaluate("e => e.scrollIntoView({block:'end'})")
        row = '[data-issue="APP-18"]'
        target = page.locator('[data-day="16"]')
        swipe(page, page.locator(".due " + row + " .grip"), target)
        expect(page.locator(".due " + row)).to_have_count(0)
        target.locator(".date").tap()
        expect(page.locator(".due " + row)).to_have_count(1)


def center(locator):
    box = locator.bounding_box()
    return box["x"] + box["width"] / 2, box["y"] + box["height"] / 2


def swipe(page, start, target=None):
    x, y = center(start)
    end_x, end_y = center(target) if target is not None else (x, y - 110)
    touch = page.context.new_cdp_session(page)
    for step in range(11):
        point = {"x": x + (end_x - x) * step / 10, "y": y + (end_y - y) * step / 10}
        touch.send("Input.dispatchTouchEvent", {
            "type": "touchMove" if step else "touchStart",
            "touchPoints": [point],
        })
    expect(page.locator(".touch-card")).to_have_count(int(target is not None))
    touch.send("Input.dispatchTouchEvent", {"type": "touchEnd", "touchPoints": []})


if __name__ == "__main__":
    unittest.main()

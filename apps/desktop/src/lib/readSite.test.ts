// @vitest-environment jsdom
// Tests the reader script (src-tauri/src/read_site.js) in jsdom, run the way the app runs it: as
// an expression that gives the JSON string.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";

// The npm scripts run from apps/desktop, so the path is taken from there.
const script = readFileSync(join(process.cwd(), "src-tauri", "src", "read_site.js"), "utf8");

interface Answer {
  kind: string;
  url: string;
  html: string | null;
}

function run(): Answer {
  const json = (0, eval)(`(${script})()`) as string;
  return JSON.parse(json) as Answer;
}

function setPage(title: string, body: string): void {
  document.title = title;
  document.body.innerHTML = body;
}

const AO3_FACTS =
  '<dl class="work meta group"><dt class="rating">Rating:</dt><dd><a class="tag">General Audiences</a></dd></dl>';
const AO3_WORK =
  '<div id="workskin"><h2 class="title heading">Invented Title</h2><div id="chapters" class="userstuff"><p>Story words here.</p></div></div>';
const FF_PAGE =
  '<div id="pre_story_links"><a href="/book/Lamp-Song/">Lamp Song</a></div>' +
  '<div id="profile_top"><b class="xcontrast_txt">Invented</b></div>' +
  '<select id="chap_select"><option value="1" selected>1. Start</option></select>' +
  '<div id="storytext"><p>Invented story text.</p></div>';

afterEach(() => {
  document.title = "";
  document.body.innerHTML = "";
  Reflect.deleteProperty(document, "readyState");
});

describe("read_site.js", () => {
  it("returns the AO3 facts list and work text as a fic", () => {
    setPage("Invented work", AO3_FACTS + AO3_WORK);
    const answer = run();
    expect(answer.kind).toBe("fic");
    expect(answer.html).toContain('class="work meta group"');
    expect(answer.html).toContain("Story words here.");
    expect(answer.url).toBe(location.href);
  });

  it("returns the FF.net parts as a fic when the story holds text", () => {
    setPage("Invented story", FF_PAGE);
    const answer = run();
    expect(answer.kind).toBe("fic");
    expect(answer.html).toContain('id="pre_story_links"');
    expect(answer.html).toContain('id="chap_select"');
    expect(answer.html).toContain("Invented story text.");
  });

  it("is not a fic when the FF.net story is empty", () => {
    setPage("Invented story", '<div id="storytext">   </div><p>Some page text</p>');
    expect(run()).toMatchObject({ kind: "other", html: null });
  });

  it("is not a fic when AO3 has its work text but no facts list", () => {
    setPage("Invented work", AO3_WORK);
    expect(run()).toMatchObject({ kind: "other", html: null });
  });

  it("reports a human check with no html", () => {
    setPage("Just a moment...", "<p>Checking the browser</p>");
    expect(run()).toMatchObject({ kind: "check", html: null });
  });

  it("reports a sign-in wall, a block and a missing story with no html", () => {
    setPage("Invented", "<p>This work is only available to registered users.</p>");
    expect(run()).toMatchObject({ kind: "login", html: null });
    setPage("Invented", "<p>You have been blocked from this site.</p>");
    expect(run()).toMatchObject({ kind: "blocked", html: null });
    setPage("Invented", "<p>Story not found</p>");
    expect(run()).toMatchObject({ kind: "missing", html: null });
    // As FF.net draws it: two lines with no space between, on a page that is otherwise whole.
    setPage("FanFiction", '<div>Betas</div><div class="panel_warning"><span>Story Not Found</span><hr><span>Story is unavailable for reading. (A)</span></div><iframe src="https://challenges.cloudflare.com/x"></iframe>');
    expect(run()).toMatchObject({ kind: "missing", html: null });
  });

  it("reports loading while the document is still loading or the page is empty", () => {
    setPage("", "");
    expect(run()).toMatchObject({ kind: "loading", html: null });
    setPage("Invented", "<p>Half drawn</p>");
    Object.defineProperty(document, "readyState", { value: "loading", configurable: true });
    expect(run()).toMatchObject({ kind: "loading", html: null });
  });

  it("changes nothing on the page", () => {
    setPage("Invented story", FF_PAGE);
    const before = document.body.innerHTML;
    run();
    expect(document.body.innerHTML).toBe(before);
  });
});

describe("the page FF.net gives to phones", () => {
  it("is a fic, with the links that tell the chapter count", () => {
    window.history.pushState({}, "", "/s/5/1/");
    setPage(
      "Invented story",
      '<div id="content"><b>Invented</b> Rated: T</div><div id="storycontent"><p>Invented text. <a href="/s/5/99/">a</a></p></div>' +
        '<a href="/s/5/31/">31</a><a href="/s/8/40/">Another story</a><select id="jump"><option value="1">Chapter 1</option></select>',
    );
    const answer = run();
    expect(answer.kind).toBe("fic");
    const nav = String(answer.html).split('<div id="story_nav">')[1];
    expect(nav).toContain("/s/5/31/");
    expect(nav).not.toContain("/s/8/40/");
    expect(nav).not.toContain("/s/5/99/");
    window.history.pushState({}, "", "/");
  });
});

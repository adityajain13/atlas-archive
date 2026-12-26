// Read-only. Runs inside the site window and returns one object of counts and yes/no facts.
// It changes nothing on the page, stores nothing, and returns no page text, names or cookies.
// Phrase checks read the page text only to match it; the text itself is never returned.
function readPage(doc, href) {
  try {
    const host = (() => {
      try {
        return new URL(href).hostname;
      } catch (e) {
        return "";
      }
    })();
    const isAo3 = host === "archiveofourown.org" || host.endsWith(".archiveofourown.org");
    const title = (doc.title || "").trim();
    const bodyText = doc.body ? doc.body.textContent || "" : "";
    const pageText = title + "\n" + bodyText;
    const countWords = (text) => text.split(/\s+/).filter(Boolean).length;
    // innerText puts a break between blocks, so "one</p><p>two" counts as two words.
    const textOf = (el) => (typeof el.innerText === "string" ? el.innerText : el.textContent || "");

    // The story element, when the page has one.
    const ficEl =
      doc.querySelector("#chapters .userstuff[role='article']") ||
      doc.querySelector("#chapters > .userstuff") ||
      doc.querySelector("#workskin") || doc.querySelector("#storytext");

    const challengeFrame = Array.from(doc.querySelectorAll("iframe[src]")).some((f) =>
      (f.getAttribute("src") || "").includes("challenges.cloudflare.com")
    );
    const challenge =
      title.startsWith("Just a moment") ||
      challengeFrame ||
      doc.querySelector("#challenge-form, #challenge-running, [name='cf-turnstile-response']") !== null;

    const blocked = /you have been blocked|error 1020|retry later/i.test(pageText);
    const login = /only available to registered users/i.test(pageText);
    const adult = doc.querySelector('a[href*="view_adult=true"]') !== null;
    const missing = /\bstory not found\b|\bpage not found\b|error 404/i.test(pageText);

    let kind = "other";
    if (ficEl) kind = "fic";
    else if (challenge) kind = "check";
    else if (blocked) kind = "blocked";
    else if (login) kind = "login";
    else if (adult) kind = "adult";
    else if (missing) kind = "missing";

    let chapters = null;
    const chapterCell = doc.querySelector("dd.chapters");
    if (chapterCell) {
      const m = /\/\s*(\d+)\s*$/.exec(chapterCell.textContent || "");
      if (m) chapters = Number(m[1]);
    }
    const select = doc.querySelector("#chap_select");
    if (select && select.options && select.options.length > 0) {
      chapters = select.options.length;
    }

    let epub = null;
    for (const a of doc.querySelectorAll("li.download a")) {
      if (a.pathname && a.pathname.endsWith(".epub")) {
        epub = a.href;
        break;
      }
    }

    const signedIn = isAo3 && doc.body ? doc.body.classList.contains("logged-in") : null;

    return {
      kind: kind,
      chapters: chapters,
      words: ficEl ? countWords(textOf(ficEl)) : 0,
      epub: kind === "fic" ? epub : null,
      signedIn: signedIn,
    };
  } catch (e) {
    return { kind: "other", chapters: null, words: 0, epub: null, signedIn: null };
  }
}

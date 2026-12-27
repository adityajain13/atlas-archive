// Read-only. A function expression: the caller runs it as (script)(), inside the site window. It returns
// one JSON string: {"kind", "url", "html"}. It changes nothing on the page and stores nothing. Only a fic
// carries html: the facts list and work text on AO3, or the breadcrumbs, profile, chapter list and story
// on FF.net.
function () {
  function out(kind, html) {
    return JSON.stringify({ kind: kind, url: String(location.href), html: html });
  }
  try {
    // Once the document is parsed the story is all there. Pictures and ads may still be loading.
    if (document.readyState === "loading") {
      return out("loading", null);
    }
    var doc = document;
    var title = (doc.title || "").trim();
    var bodyText = doc.body ? doc.body.textContent || "" : "";
    var pageText = title + "\n" + bodyText;

    var workskin = doc.querySelector("#workskin");
    var workMeta = doc.querySelector("dl.work.meta");
    if (workskin && workMeta) {
      return out("fic", workMeta.outerHTML + "\n" + workskin.outerHTML);
    }
    var storytext = doc.querySelector("#storytext");
    if (storytext && (storytext.textContent || "").trim().length > 0) {
      var parts = ["#pre_story_links", "#profile_top", "#chap_select", "#storytext"].map(function (sel) {
        var el = doc.querySelector(sel);
        return el ? el.outerHTML : "";
      });
      return out("fic", parts.filter(Boolean).join("\n"));
    }

    if (doc.readyState !== "complete") {
      return out("loading", null);
    }
    var challengeFrame = Array.prototype.some.call(doc.querySelectorAll("iframe[src]"), function (f) {
      return (f.getAttribute("src") || "").indexOf("challenges.cloudflare.com") !== -1;
    });
    var check =
      title.indexOf("Just a moment") === 0 ||
      challengeFrame ||
      doc.querySelector("#challenge-form, #challenge-running, [name='cf-turnstile-response']") !== null;
    if (check) {
      return out("check", null);
    }
    if (/you have been blocked|error 1020|retry later/i.test(pageText)) {
      return out("blocked", null);
    }
    if (/only available to registered users/i.test(pageText)) {
      return out("login", null);
    }
    if (/\bstory not found\b|\bpage not found\b|error 404/i.test(pageText)) {
      return out("missing", null);
    }
    if (bodyText.trim().length === 0) {
      return out("loading", null);
    }
    return out("other", null);
  } catch (e) {
    return out("other", null);
  }
}

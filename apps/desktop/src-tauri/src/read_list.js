// Read-only. A function expression, run as (script)() inside the site window while the person's own list is being read:
// AO3 bookmarks, FF.net favourites or an AO3 series. It returns one JSON string: {"kind", "url", "html", "account"}. It never looks at
// what is typed anywhere, and a sign in page gives nothing but the word "sign_in". Only a list carries html: its rows,
// the links to the other pages and the line with the count. account is the AO3 name in the page's own menu.
function () {
  var account = null;
  function out(kind, html) {
    return JSON.stringify({ kind: kind, url: String(location.href), html: html, account: account });
  }
  function all(sel) {
    return Array.prototype.map.call(document.querySelectorAll(sel), function (el) {
      return el.outerHTML;
    });
  }
  try {
    if (document.readyState === "loading") {
      return out("loading", null);
    }
    var doc = document;
    var title = (doc.title || "").trim();
    var bodyText = doc.body ? doc.body.textContent || "" : "";
    var path = location.pathname;
    var ao3 = /(^|\.)archiveofourown\.org$/.test(location.hostname);
    var challenged =
      title.indexOf("Just a moment") === 0 ||
      doc.querySelector("#challenge-form, #challenge-running") !== null;

    if (ao3) {
      var menu = doc.querySelector('#greeting a[href^="/users/"]');
      var name = menu && /^\/users\/([\w-]+)/.exec(menu.getAttribute("href") || "");
      // The menu of a visitor has a link to sign in, which is also under /users/.
      if (name && name[1] !== "login" && name[1] !== "new" && name[1] !== "password") {
        account = name[1];
      }
      if (/^\/series\/\d+\/?$/.test(path) && doc.querySelector("#main ul.series.index, #main li.work")) {
        if (doc.readyState !== "complete" && !doc.querySelector("#footer")) {
          return out("loading", null);
        }
        return out("list", all("#main h2.heading, #main dl.series dd.works, #main li.work, #main ol.pagination").join("\n"));
      }
      if (/^\/users\/[\w-]+\/bookmarks\/?$/.test(path) && doc.querySelector("#main h2.heading")) {
        if (doc.readyState !== "complete" && !doc.querySelector("#footer")) {
          return out("loading", null);
        }
        return out("list", all("#main h2.heading, #main li.bookmark, #main ol.pagination").join("\n"));
      }
    } else {
      // The end of a long profile can still be on its way.
      if (doc.readyState === "complete" && !challenged) {
        if (/^\/u\/\d+/.test(path)) {
          var kept = all(".favstories");
          if (kept.length > 0) {
            return out("list", kept.join("\n"));
          }
        }
        if (/^\/favorites\/story\.php/.test(path) && !doc.querySelector('input[type="password"]')) {
          var rows = Array.prototype.filter.call(doc.querySelectorAll("tr"), function (tr) {
            return !tr.querySelector("tr") && tr.querySelector('a[href*="/s/"]');
          });
          var links = all('a[href*="story.php"]');
          return out(
            "list",
            "<table>" + rows.map(function (tr) { return tr.outerHTML; }).join("") + "</table>" + links.join(" ")
          );
        }
      }
    }

    if (doc.readyState !== "complete") {
      return out("loading", null);
    }
    if (challenged) {
      return out("check", null);
    }
    if (/you have been blocked|error 1020|retry later/i.test(title + "\n" + bodyText)) {
      return out("blocked", null);
    }
    if (bodyText.trim().length === 0) {
      return out("loading", null);
    }
    if (/^\/series\//.test(path) && /page not found|error 404/i.test(title + "\n" + bodyText)) {
      return out("gone", null);
    }
    if (ao3) {
      return out(account ? "signed_in" : "sign_in", null);
    }
    var visitor = doc.querySelector('input[type="password"], a[href*="/login.php"]') !== null;
    return out(visitor ? "sign_in" : "signed_in", null);
  } catch (e) {
    return out("loading", null);
  }
}

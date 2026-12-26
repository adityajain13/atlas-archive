(function () {
  "use strict";

  const core = window.__TAURI__.core;
  const events = window.__TAURI__.event;

  const form = document.getElementById("open-form");
  const input = document.getElementById("link-input");
  const formStatus = document.getElementById("form-status");
  const copyButton = document.getElementById("copy-button");
  const copyStatus = document.getElementById("copy-status");
  const rowsList = document.getElementById("rows");
  const empty = document.getElementById("empty");

  function errorText(err) {
    return typeof err === "string" ? err : "Something went wrong.";
  }

  function makeButton(label, action, rowId) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "secondary";
    button.textContent = label;
    button.addEventListener("click", () => {
      const command = action === "download" ? "download_epub" : "next_chapter";
      core
        .invoke(command, { rowId: rowId })
        .then(() => {
          formStatus.textContent = "";
        })
        .catch((err) => {
          formStatus.textContent = errorText(err);
        });
    });
    return button;
  }

  function renderRow(row) {
    const item = document.createElement("li");
    item.className = "row";

    const title = document.createElement("p");
    title.className = "row-title";
    title.textContent = row.site + " fic " + row.number;
    item.appendChild(title);

    const lines = document.createElement("ul");
    lines.className = "lines";
    for (const line of row.lines) {
      const li = document.createElement("li");
      li.className = "line " + line.tone;
      li.textContent = line.text;
      lines.appendChild(li);
    }
    item.appendChild(lines);

    if (row.can_download || row.can_next) {
      const actions = document.createElement("div");
      actions.className = "actions";
      if (row.can_download) {
        actions.appendChild(makeButton("Download the EPUB", "download", row.id));
      }
      if (row.can_next) {
        actions.appendChild(makeButton("Try the next chapter", "next", row.id));
      }
      item.appendChild(actions);
    }
    return item;
  }

  function render(rows) {
    rowsList.replaceChildren(...rows.map(renderRow));
    empty.hidden = rows.length > 0;
  }

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    formStatus.textContent = "";
    core
      .invoke("open_link", { input: input.value })
      .then(() => {
        formStatus.textContent = "Opening in the other window.";
      })
      .catch((err) => {
        formStatus.textContent = errorText(err);
      });
  });

  copyButton.addEventListener("click", () => {
    copyStatus.textContent = "";
    core
      .invoke("results_text")
      .then((text) => navigator.clipboard.writeText(text))
      .then(() => {
        copyStatus.textContent = "Results copied.";
      })
      .catch(() => {
        copyStatus.textContent = "Copy did not work here.";
      });
  });

  events.listen("rows", (event) => render(event.payload));
  core.invoke("get_rows").then(render).catch(() => {});
})();

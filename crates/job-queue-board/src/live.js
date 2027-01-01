setInterval(async () => {
  const old = document.getElementById("live");
  if (document.hidden || !old || old.querySelector("details[open]") || old.contains(document.activeElement) || String(getSelection())) return;
  const answer = await fetch(location.href).catch(() => null);
  if (!answer?.ok) return;
  const page = new DOMParser().parseFromString(await answer.text(), "text/html").getElementById("live");
  if (page) old.replaceChildren(...page.childNodes);
}, 5000);

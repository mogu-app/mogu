"use strict";

const content = $("#content");
let panelWidth, drawerHeight, collapsed, listScroll;
function resetPanelSize() {
  listScroll = 0;
  panelWidth = 324;
  drawerHeight = null;
  collapsed = false;
}

function action(name, symbol, run) {
  const button = element("button");
  button.ariaLabel = name;
  button.append(icon(symbol));
  button.onclick = run;
  return button;
}

function appendIssueRow(button, issue, symbol) {
  const title = element("span", "", "summary");
  const meta = [issue.id, issue.project?.[lang], !filter().mine && owner(issue)].filter(Boolean);
  title.append(element("span", issue.title[lang]), element("small", meta.join(" · ")));
  button.append(element("b", "", "grip"), dot(issue), title, icon(symbol));
}

function renderPanel() {
  calendar.querySelector(".selected")?.classList.remove("selected");
  calendar.querySelector("[aria-current]")?.removeAttribute("aria-current");
  if (selection?.issue) {
    calendar.querySelector('[data-issue="' + selection.issue.id + '"]')?.setAttribute("aria-current", "true");
  }
  panel.hidden = !selection;
  $("#sidebar").setAttribute("aria-expanded", String(!!selection));
  $("#sidebar").title = $("#sidebar").ariaLabel = selection
    ? t("사이드바 닫기", "Close sidebar") : t("오늘 일정 열기", "Show today");
  (selection ? panel : demo).append($("#notice"));
  renderNotice();
  content.replaceChildren();
  if (!selection) return;

  const {day, issue} = selection;
  $('[data-day="' + day + '"]').classList.add("selected");
  const bar = element("div", "", "panel-header");
  const heading = element("h3");
  heading.id = "heading";
  heading.tabIndex = -1;
  const close = action(t("닫기", "Close"), "cross", closePanel);
  close.id = "close";
  content.append(bar);
  if (issue) {
    const back = action(t("목록", "List"), "left", backToList);
    back.append(t("목록", "List"));
    back.className = "back";
    if (selection.viaList) bar.append(back);
    bar.append(close);
    heading.textContent = issue.title[lang];
    renderDetail(issue, heading);
  } else {
    const year = date(day).getFullYear() === new Date(2026, 11 + offset, 1).getFullYear() ? {} : {year: "numeric"};
    for (const compact of [false, true]) {
      const weekday = compact ? "short" : "long";
      const label = lang ? format(day, {...year, month: "short", day: "numeric", weekday}) :
        format(day, {...year, month: "long", day: "numeric"}) +
          (compact ? "(" + format(day, {weekday}) + ")" : " " + format(day, {weekday}));
      heading.append(element("span", label, compact ? "compact" : "full"));
    }
    bar.append(heading);
    for (const step of [-1, 1]) {
      const target = day + step;
      const name = step < 0 ? t("이전 날", "Previous day") : t("다음 날", "Next day");
      const next = action(name, "left", () => openPanel(target, null, selection.origin));
      if (step > 0) next.className = "next-day";
      next.disabled = !$('[data-day="' + target + '"]');
      bar.append(next);
    }
    bar.append(close);
    renderDay(day);
  }
  sizePanel();
  if ($(".results")) $(".results").scrollTop = listScroll;
}

function renderDetail(issue, heading) {
  const detail = element("div", "", "detail");
  const details = element("dl");
  const status = element("select");
  status.ariaLabel = t("상태", "Status");
  for (const name of states) status.add(new Option(name[lang]));
  status.selectedIndex = issue.state;
  status.onchange = () => {
    issue.state = status.selectedIndex;
    render();
    $("dd select").focus();
  };
  for (const [name, value] of [
    [t("상태", "Status"), ""], [t("마감일", "Due date"), dateLabel(issue.day)],
    [t("담당자", "Assignee"), owner(issue)], [t("팀", "Team"), teams[issue.team][lang]],
    [t("프로젝트", "Project"), issue.project?.[lang] || t("없음", "None")],
  ]) {
    const field = element("dd", value);
    if (!value) field.append(dot(issue), status, icon("chevron"));
    details.append(element("dt", name), field);
  }
  detail.append(element("small", issue.id), heading, details);
  if (issue.description) detail.append(element("p", issue.description));
  content.append(detail);
}

function renderDay(day) {
  const add = action(t("새 이슈", "New issue"), "plus", () => openComposer(day, add));
  add.id = "new-issue";
  add.append(t("새 이슈", "New issue"));
  const list = element("div", "", "due");
  const rows = dueOn(day);
  for (const row of rows) list.append(issueButton(row, true));
  if (!rows.length) list.append(element("p", t("이날 마감인 이슈가 없습니다.", "No issues due on this day.")));

  const split = element("div");
  split.id = "split";
  split.tabIndex = 0;
  split.setAttribute("role", "separator");
  split.setAttribute("aria-orientation", "horizontal");
  split.ariaLabel = t("미지정 목록 높이", "Unscheduled list height");
  resizeWith(split, "y");

  const drawer = element("div", "", "drawer");
  const toggle = action(t("마감일 미지정", "No due date"), "chevron", () => {
    collapsed = !collapsed;
    sizePanel();
  });
  toggle.id = "collapse";
  const title = element("span", t("마감일 미지정", "No due date"), "drawer-title");
  toggle.prepend(title);
  const input = element("input");
  input.type = "search";
  input.id = "search";
  input.placeholder = input.ariaLabel = t("이슈 검색", "Search issues");
  input.value = search;
  input.oninput = () => {
    search = input.value;
    listScroll = $(".results").scrollTop = 0;
    renderUnscheduled();
  };
  drawer.append(toggle, input, element("div", "", "results"));
  content.append(add, list, split, drawer);
  renderUnscheduled();
  const results = $(".results");
  results.onscroll = () => { if (results.isConnected && !results.hidden) listScroll = results.scrollTop; };
}

function renderUnscheduled() {
  const results = $(".results");
  results.replaceChildren();
  const all = issues.filter(row => row.day === null && visible(row));
  const title = $(".drawer-title");
  title.querySelector("small")?.remove();
  for (const row of all) {
    const label = [row.id, teams[row.team][lang], row.project?.[lang], row.title[lang]].join(" ");
    if (!label.toLowerCase().includes(search.trim().toLowerCase())) continue;
    const button = element("button", "", "undated");
    enableDrag(button, row);
    appendIssueRow(button, row, "plus");
    button.ariaLabel = label + t(" · 마감일 지정 ", " · Set due date ") + fullDate(selection.day);
    button.onclick = () => assign(row, selection.day);
    results.append(button);
  }
  const count = results.childElementCount;
  const label = search.trim()
    ? t("검색 결과 " + count + "건", count + (count === 1 ? " search result" : " search results"))
    : String(count);
  title.append(element("small", label));
  $("#collapse").ariaLabel = t("마감일 미지정", "No due date") + " " + label;
  if (!count) results.append(element("p", all.length
    ? t("검색 결과가 없습니다.", "No results.") : t("미지정 이슈가 없습니다.", "All issues scheduled.")));
}

// Both dividers measure from the far edge, so dragging left or up grows the pane.
function resizeWith(handle, axis) {
  const across = axis === "x";
  const coordinate = event => across ? event.clientX : event.clientY;
  const current = () => Number(handle.getAttribute("aria-valuenow"));
  const set = value => {
    if (across) panelWidth = value;
    else drawerHeight = value;
    sizePanel();
  };
  let start;
  handle.onpointerdown = event => {
    if (event.button || !event.isPrimary) return;
    handle.setPointerCapture(event.pointerId);
    start = current() + coordinate(event);
  };
  handle.onpointermove = event => {
    if (handle.hasPointerCapture(event.pointerId)) set(start - coordinate(event));
  };
  handle.ondblclick = () => set(across ? 324 : null);
  handle.onkeydown = event => {
    if (event.key === "Enter") return handle.ondblclick();
    const keys = across ? ["ArrowRight", "ArrowLeft"] : ["ArrowDown", "ArrowUp"];
    if (!keys.includes(event.key)) return;
    event.preventDefault();
    set(current() + (event.key === keys[0] ? -16 : 16));
  };
}

function constrain(handle, value, min, max) {
  const size = Math.round(Math.max(min, Math.min(value, max)));
  handle.setAttribute("aria-valuemin", min);
  handle.setAttribute("aria-valuemax", max);
  handle.setAttribute("aria-valuenow", size);
  return size + "px";
}
function sizePanel() {
  if (panel.hidden) return;
  const max = Math.max(280, Math.min(Math.floor(demo.clientWidth / 2), demo.clientWidth - 336));
  panel.style.setProperty("--width", constrain($("#resize"), panelWidth, 280, max));
  if (selection.issue) return;
  const height = content.clientHeight;
  const split = $("#split");
  split.hidden = $("#search").hidden = $(".results").hidden = collapsed;
  $("#collapse").setAttribute("aria-expanded", String(!collapsed));
  $(".drawer").style.height = collapsed ? "44px" :
    constrain(split, drawerHeight ?? height * 2 / 3, 160, Math.max(160, height - 158));
}

resizeWith($("#resize"), "x");
const panelObserver = new ResizeObserver(sizePanel);
panelObserver.observe(content);
panelObserver.observe(demo);
localize();
reset();

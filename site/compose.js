"use strict";

// Quick entry and the details panel share the same controls and draft.
function openComposer(day, origin) {
  if ($("#composer")) return;
  const dialog = element("dialog");
  dialog.id = "composer";
  dialog.setAttribute("aria-labelledby", "compose-heading");
  const form = element("div", "", "compose-form");
  const confirm = element("div", "", "compose-confirm");
  confirm.hidden = true;
  dialog.append(form, confirm);

  function button(name, text, onClick) {
    const control = element("button", text);
    control.type = "button";
    control.id = "compose-" + name;
    control.onclick = onClick;
    return control;
  }

  function glyph(path) {
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("viewBox", "0 0 24 24");
    const line = document.createElementNS(svg.namespaceURI, "path");
    line.setAttribute("d", path);
    svg.append(line);
    return svg;
  }

  const head = element("div", "", "compose-head");
  const heading = element("strong", t("새 이슈", "New issue"));
  heading.id = "compose-heading";
  const due = element("span", dateLabel(day));
  due.prepend(glyph("M4 5h16v16H4zM8 3v4m8-4v4M4 10h16"));
  const close = button("close", "", cancel);
  close.ariaLabel = t("취소", "Cancel");
  close.append(icon("cross"));
  head.append(heading, due, close);

  const body = element("div", "", "compose-body");
  const title = element("input");
  title.id = "compose-title";
  title.autofocus = true;
  title.placeholder = title.ariaLabel = t("이슈 제목", "Issue title");
  const description = element("textarea");
  description.id = "compose-description";
  description.ariaLabel = t("설명", "Description");
  description.placeholder = t("설명 추가", "Add a description");
  const fields = element("div", "", "compose-fields");
  body.append(title, description, fields);

  function field(name, label, path, placeholder) {
    const row = element("label");
    const select = element("select");
    select.id = "compose-" + name;
    select.ariaLabel = label;
    select.add(new Option(placeholder, ""));
    const control = element("span");
    control.append(glyph(path), select, icon("chevron"));
    row.append(element("span", label), control);
    fields.append(row);
    return select;
  }

  const team = field("team", t("팀", "Team"), "M3 20v-2q0-5 6-5t6 5v2M5 7a4 4 0 1 0 8 0 4 4 0 1 0-8 0M16 4q6 3 0 6m2 4q3 1 3 6", t("팀 선택", "Select team"));
  const assignee = field("owner", t("담당자", "Assignee"), "M4 21a8 8 0 0 1 16 0M8 7a4 4 0 1 0 8 0 4 4 0 1 0-8 0", t("미지정", "Unassigned"));
  const status = field("status", t("상태", "Status"), "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0", t("팀 기본값", "Team default"));
  const project = field("project", t("프로젝트", "Project"), "M3 5h7l2 3h9v12H3z", t("없음", "None"));
  const members = new Set(issues.filter(row => row.space === space.selectedIndex && row.owner).map(row => row.owner));
  for (const [id, name] of Object.entries(teams)) team.add(new Option(name[lang], id));
  team.options[0].disabled = true;
  assignee.add(new Option(t("나", "Me"), "self"));
  for (const name of members) assignee.add(new Option(name, name));
  states.forEach((name, i) => status.add(new Option(name[lang], String(i))));
  for (const select of [assignee, status, project]) select.disabled = true;

  const error = element("div", "", "compose-error");
  error.setAttribute("role", "alert");
  const actions = element("div", "", "compose-actions");
  const expand = button("details", t("세부 정보", "Details"), () => {
    dialog.classList.add("expanded");
    head.insertBefore(element("span", space.selectedOptions[0].textContent), close);
    const dateRow = element("div", "", "compose-date");
    dateRow.append(element("span", t("마감일", "Due date")), due);
    fields.prepend(dateRow);
    position();
    description.focus();
  });
  expand.prepend(glyph("M3 4h18v16H3zM15 4v16"));
  const submit = button("submit", t("데모에 만들기", "Create in demo"), () => {
    if (!dialog.open || submit.disabled) return;
    if (!title.value.trim()) {
      error.textContent = t("제목을 입력해 주세요.", "Enter a title.");
      title.focus();
      return;
    }
    submit.disabled = true;
    addDemoIssue({
      day, title: title.value.trim(), team: team.value, state: Number(status.value),
      owner: assignee.value === "self" ? "" : assignee.value || null,
      description: description.value.trim(), project: project.value ? projects[team.value] : null,
    });
    finish();
  });
  submit.disabled = true;
  title.oninput = () => { error.textContent = ""; };
  actions.append(expand, submit);
  form.append(head, body, error, actions);

  team.onchange = () => {
    if (assignee.disabled && filter().mine) assignee.value = "self";
    assignee.disabled = status.disabled = project.disabled = submit.disabled = false;
    // Assignees are shared, but each team has its own status IDs (even for identical names) and project.
    for (const select of [status, project]) {
      const row = select.closest("label");
      row.querySelector("small")?.remove();
      if (select.value) {
        const note = element("small", t("팀 변경으로 해제", "Team changed"));
        row.append(note);
        select.onchange = () => note.remove();
        select.value = "";
      }
    }
    project.length = 1;
    project.add(new Option(projects[team.value][lang], team.value));
  };

  let resume;
  const question = element("strong", t("작성 중인 초안을 폐기할까요?", "Discard this draft?"));
  question.id = "compose-question";
  const keep = button("keep", t("계속 작성", "Keep editing"), cancel);
  const discard = button("discard", t("폐기", "Discard"), finish);
  const options = element("div", "", "compose-actions");
  options.append(keep, discard);
  confirm.append(question, options);

  function cancel() {
    if (confirm.hidden && !title.value && !description.value && !team.value) return finish();
    if (confirm.hidden) resume = form.contains(document.activeElement) ? document.activeElement : title;
    confirm.hidden = !confirm.hidden;
    form.hidden = !confirm.hidden;
    dialog.setAttribute("aria-labelledby", confirm.hidden ? heading.id : question.id);
    (confirm.hidden ? resume : keep).focus();
  }

  function finish() {
    dialog.onclose = null;
    window.removeEventListener("resize", position);
    dialog.close();
    dialog.remove();
    const target = origin?.offsetWidth ? origin : $('[data-day="' + day + '"] .date') || $("#today");
    target.focus({preventScroll: true});
    target.scrollIntoView({block: "nearest", behavior: "instant"});
  }

  // Match the native 440px popover and 400px right drawer within the visible calendar.
  const demo = $("#demo");
  function position() {
    let area = demo.getBoundingClientRect();
    if (Math.min(area.bottom, innerHeight) - Math.max(area.top, 0) < Math.min(innerHeight, 360)) {
      demo.scrollIntoView({block: "center", behavior: "instant"});
      area = demo.getBoundingClientRect();
    }
    const anchor = origin.getBoundingClientRect();
    const expanded = dialog.classList.contains("expanded");
    const top = Math.max(area.top, 0);
    const bottom = Math.min(area.bottom, innerHeight);
    const width = Math.min(area.width - 16, expanded ? 400 : 440);
    const height = expanded ? bottom - top : Math.min(bottom - top - 16, width < 388 ? 334 : 244);
    const x = anchor.x + anchor.width / 2;
    const left = x + width + 36 < area.right ? x + 28 : Math.max(area.left + 8, x - width - 28);
    const y = anchor.y + (anchor.height - height) / 2;
    dialog.classList.toggle("compact", bottom - top < 540);
    dialog.style.width = width + "px";
    dialog.style.height = height + "px";
    dialog.style.top = (expanded ? top : Math.max(top + 8, Math.min(bottom - height - 8, y))) + "px";
    dialog.style.left = (expanded ? area.right - width : left) + "px";
  }

  dialog.onkeydown = event => {
    event.stopPropagation();
    if (event.key !== "Escape") return;
    // A second native dialog cancel can be non-cancelable in Chrome.
    event.preventDefault();
    if (event.repeat || event.isComposing) return;
    if (event.target.matches("select:where(:open)")) {
      event.target.blur();
      event.target.focus();
      return;
    }
    cancel();
  };
  dialog.oncancel = event => {
    if (!event.cancelable) return;
    event.preventDefault();
    cancel();
  };
  dialog.onclose = finish;
  demo.append(dialog);
  dialog.showModal();
  position();
  window.addEventListener("resize", position);
}

'use strict';
(() => {
  const themes = new Map([
    ['amber', '铲金'], ['jade', '灵玉青'], ['violet', '星紫'], ['ocean', '深海蓝']
  ]);
  const root = document.documentElement;
  const key = 'yikeTheme';
  // Restore before the first paint, including when the library is unavailable.
  let saved;
  try { saved = localStorage.getItem(key); } catch {}
  root.dataset.theme = themes.has(saved) ? saved : 'amber';

  document.addEventListener('DOMContentLoaded', () => {
    const options = document.querySelector('#themeChoices');
    const name = document.querySelector('#themeName');
    name.textContent = themes.get(root.dataset.theme);
    for (const [id, title] of themes) {
      const label = document.createElement('label');
      label.dataset.tip = title;
      const preview = document.createElement('span');
      preview.dataset.theme = id;
      preview.className = 'themePreview';
      preview.setAttribute('aria-hidden','true');
      const input = document.createElement('input');
      input.type = 'radio';
      input.name = 'palette';
      input.setAttribute('aria-label',title);
      input.value = id;
      input.checked = root.dataset.theme === id;
      label.append(preview,input);
      options.append(label);
    }
    options.addEventListener('change', e => {
      const id = e.target.value;
      if (!themes.has(id)) return;
      root.dataset.theme = id;
      name.textContent = themes.get(id);
      try { localStorage.setItem(key, id); } catch {}
    });
  });
})();

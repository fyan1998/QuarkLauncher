(async () => {
  const call = (cmd, args = {}) => window.__TAURI__.core.invoke('rpc', { cmd, args });
  const $ = (s) => document.querySelector(s);
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const check = (v, label) => {
    if (!v) throw Error(label);
  };
  const click = (s) => {
    const el = $(s);
    check(el, 'missing ' + s);
    el.click();
  };
  const screen = async (id) => {
    await wait(240);
    await call('screen', { id });
  };
  const ready = async (s) => {
    for (let n = 0; n < 280 && !$(s); n++) await wait(50);
    check($(s), 'timeout ' + s);
  };
  try {
    await ready('.welcome [data-act=notice]');
    const checkBrand = (subtitle) => {
      const label = $('.brand strong');
      const detail = $('.brand small');
      check(label.textContent === 'QuarkLauncher', 'desktop brand');
      check(detail.textContent === subtitle, 'desktop subtitle');
      const limit = $('#sidebar').getBoundingClientRect().right - 5;
      check(
        [label, detail].every((el) => el.getBoundingClientRect().right < limit),
        'brand fits sidebar',
      );
    };
    checkBrand('夸克网盘 第三方工具');
    await screen('welcome');
    click('.welcome [data-act=notice]');
    await ready('#dialog[open].usage-notice article');
    const notice = $('.usage-notice article');
    check(
      ['无偿', 'Ubuntu', '书面许可', 'MIT', '依法不得'].every((s) =>
        notice.textContent.includes(s),
      ),
      'Chinese usage notice',
    );
    check(
      $('.usage-notice [data-act=terms]') && $('.usage-notice [data-act=official]'),
      'official references',
    );
    check(notice.scrollWidth <= notice.clientWidth, 'notice wraps');
    await screen('notice');
    click('#dialog [data-act=dismiss]');
    check($('.welcome [data-act=connect]'), 'explicit CLI session choice');
    await call('test-cancel-login');
    check($('.welcome'), 'closing the login window keeps the account disconnected');
    click('.welcome [data-act=login]');
    await ready('.file-row');
    check(!$('.welcome'), 'validated web login returns to drive');
    await wait(1600);
    await screen('files');
    click('.file-row .select-btn');
    check($('#file-actions.selected'), 'selection');
    click('[data-act=delete]');
    check($('#dialog[open] .danger'), 'delete requires confirmation');
    click('#dialog [data-act=dismiss]');
    click('[data-act=unselect]');
    click('[data-act=view-grid]');
    await ready('.tile');
    await screen('grid');
    click('[data-act=view-list]');
    click('.file-row .item-name');
    await ready('.trail h1');
    await ready('.file-row');
    click('#back');
    await ready('.file-row');
    $('#search').value = 'Photo';
    $('#search').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await ready('.file-row[data-key="row-1200"]');
    check(document.querySelectorAll('.file-row').length < 50, 'virtualized list');
    $('#viewport').scrollTop = 1e6;
    await wait(180);
    check($('.file-row[data-key="row-1"]'), 'last row reachable');
    click('[data-page=transfers]');
    await ready('.job.running');
    await screen('transfers');
    await call('resize', { width: 890 });
    await screen('narrow-zh');
    checkBrand('夸克网盘 第三方工具');
    await call('resize', { width: 1220 });
    await wait(240);
    click('[data-act=uploads]');
    check($('.job.paused'), 'uploads tab');
    click('[data-act=downloads]');
    click('[data-act=tab][data-tab=done]');
    check($('.job.done'), 'completed filter');
    click('[data-page=shares]');
    await ready('.share-buttons');
    click('[data-page=trash]');
    await ready('[data-key=trash1]');
    click('[data-page=settings]');
    click('[data-tab=account]');
    check($('#kuake-status').textContent === '已内置', 'verified bundled kuake');
    check($('#settings-form').textContent.includes('kuake CLI v1.6.0'), 'CLI version');
    await screen('kuake');
    click('[data-tab=downloads]');
    await screen('settings');
    click('[name=mode][value=limited]');
    check(!$('[name=speedLimit]').disabled, 'speed settings');
    click('[data-tab=general]');
    $('[name=theme]').value = 'dark';
    $('[name=lang]').value = 'en';
    click('[data-act=save-settings]');
    await wait(180);
    check(document.documentElement.lang === 'en', 'English');
    click('[data-tab=account]');
    check($('#kuake-status').textContent === 'Bundled', 'English CLI status');
    click('[data-act=notice]');
    await ready('#dialog[open].usage-notice article');
    check(
      $('.usage-notice article').textContent.includes('written permission'),
      'English usage notice',
    );
    click('#dialog [data-act=dismiss]');
    click('[data-page=all]');
    await ready('.file-row');
    await wait(3300);
    await screen('dark');
    await call('resize', { width: 890 });
    await screen('narrow');
    checkBrand('Third-party Quark tool');
    click('[data-page=transfers]');
    await ready('.job');
    await screen('narrow-transfers');
    await call('report', { ok: true, message: 'passed' });
  } catch (error) {
    try {
      await screen('failure');
    } catch {}
    await call('report', {
      ok: false,
      message: String(error) + ' ' + document.body.innerText.slice(0, 230),
    });
  }
})();

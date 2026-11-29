import { CloneUrl } from './clone-url';

describe('F-01.4 CloneUrl', () => {
  it.each([
    ['https://github.com/josAlba/Arka-git.git', 'Arka-git'],
    ['https://github.com/josAlba/Arka-git', 'Arka-git'],
    ['git@github.com:josAlba/arka.git', 'arka'],
    ['ssh://git@gitlab.com:2222/group/sub/proj.git', 'proj'],
    ['file:///tmp/repos/demo.git', 'demo'],
    ['/Users/ana/repos/local-repo', 'local-repo'],
    ['https://github.com/owner/repo/', 'repo'],
  ])('acepta %s y sugiere carpeta %s', (url, name) => {
    const r = CloneUrl.create(url);
    expect(r.ok).toBe(true);
    expect(r.ok && r.value.suggestedDirectoryName).toBe(name);
  });

  it.each(['', 'esto-no-es-una-url', 'ftp://x/y', '--upload-pack=evil', 'https://github.com/a b', 'http://'])('rechaza "%s"', (url) => {
    const r = CloneUrl.create(url);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error.code).toBe('clone.invalid-url');
  });

  it('detecta el host para mostrar el icono', () => {
    const r = CloneUrl.create('git@github.com:a/b.git');
    expect(r.ok && r.value.host).toBe('github.com');
  });
});

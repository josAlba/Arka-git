import { mapGitError } from './git-runner';

describe('mapGitError', () => {
  it.each([
    ['fatal: not a git repository (or any of the parent directories): .git', 'git.not-a-repository'],
    [' ! [rejected]        main -> main (fetch first)\nerror: failed to push', 'git.push-rejected'],
    ['fatal: The current branch x has no upstream branch.', 'git.no-upstream'],
    ['error: The branch \'x\' is not fully merged.', 'git.branch-not-merged'],
    ['fatal: unable to access \'https://x/\': Could not resolve host: x', 'git.network'],
    ['algo raro', 'git.failed'],
  ])('%s → %s', (stderr, code) => {
    expect(mapGitError(stderr, 1).code).toBe(code);
  });
});

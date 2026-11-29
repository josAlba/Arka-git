export interface ChatMessage {
  role: 'user' | 'assistant';
  content: string;
}

export interface Prompt {
  system: string;
  messages: ChatMessage[];
  maxTokens: number;
}

const SENSITIVE = [/(^|\/)\.env(\..*)?$/, /\.pem$/, /\.key$/, /(^|\/)id_(rsa|ed25519|ecdsa)/, /(^|\/)\.npmrc$/];
const NOISY = [/(^|\/)(package-lock\.json|yarn\.lock|pnpm-lock\.yaml|Cargo\.lock|composer\.lock|poetry\.lock|go\.sum)$/];

interface DiffFile {
  path: string;
  text: string;
}

function splitDiff(diff: string): DiffFile[] {
  const parts = diff.split(/^(?=diff --git )/m).filter((p) => p.trim());
  return parts.map((text) => {
    const m = /^diff --git a\/(.+?) b\/(.+)$/m.exec(text);
    return { path: m?.[2] ?? m?.[1] ?? 'unknown', text };
  });
}

/** Reduce el diff a maxChars repartido entre archivos, marcando lo omitido. */
export function condenseDiff(diff: string, maxChars: number): { text: string; omittedFiles: string[] } {
  const files = splitDiff(diff);
  const omittedFiles: string[] = [];
  const kept: DiffFile[] = [];
  for (const f of files) {
    if (SENSITIVE.some((r) => r.test(f.path)) || NOISY.some((r) => r.test(f.path)) || /^Binary files/m.test(f.text)) omittedFiles.push(f.path);
    else kept.push(f);
  }
  const budget = Math.max(400, Math.floor(maxChars / Math.max(1, kept.length)));
  const chunks = kept.map((f) => {
    if (f.text.length <= budget) return f.text;
    const lines = f.text.split('\n');
    const out: string[] = [];
    let size = 0;
    for (const l of lines) {
      if (size + l.length + 1 > budget) break;
      out.push(l);
      size += l.length + 1;
    }
    return `${out.join('\n')}\n[… ${lines.length - out.length} lines omitted]`;
  });
  return { text: chunks.join('\n'), omittedFiles };
}

const LANG: Record<string, string> = { es: 'español', en: 'English' };

export const PromptBuilder = {
  commitMessage(input: { diff: string; language: string; conventional: boolean; maxChars?: number }): Prompt {
    const { text, omittedFiles } = condenseDiff(input.diff, input.maxChars ?? 24_000);
    const lang = LANG[input.language] ?? input.language;
    const system = [
      'You are an expert software engineer who writes excellent git commit messages.',
      `Write the commit message in ${lang}.`,
      input.conventional
        ? 'The first line MUST follow Conventional Commits: type(optional scope): description (types: feat, fix, docs, style, refactor, perf, test, build, ci, chore, revert).'
        : 'The first line is a concise imperative summary.',
      'First line: at most 72 characters, no trailing period.',
      'Then a blank line and a short body explaining what changed and why, as "- " bullet points (omit the body for trivial changes).',
      'Output ONLY the commit message: no code fences, no quotes, no preamble.',
    ].join('\n');
    const omitted = omittedFiles.length ? `\n\nOmitted files: ${omittedFiles.join(', ')} (sensitive, lockfile or binary).` : '';
    return {
      system,
      messages: [{ role: 'user', content: `Staged diff:\n\n${text}${omitted}` }],
      maxTokens: 1024,
    };
  },

  chat(input: { repoName?: string; messages: ChatMessage[]; attachments: { label: string; content: string }[] }): Prompt {
    const system = [
      'You are Arka, a friendly git expert assistant inside a visual git client.',
      input.repoName ? `The user is working in the repository "${input.repoName}".` : '',
      'Answer in the language the user writes in. Be concise and practical.',
      'When you suggest git commands, put them in ```bash blocks; the app will offer to run them through a guided wizard.',
    ]
      .filter(Boolean)
      .join('\n');
    const messages = [...input.messages];
    const last = messages.at(-1);
    if (last && last.role === 'user' && input.attachments.length) {
      const ctx = input.attachments.map((a) => `### ${a.label}\n\n${condenseDiff(a.content, 20_000).text || a.content}`).join('\n\n');
      messages[messages.length - 1] = { role: 'user', content: `${ctx}\n\n---\n\n${last.content}` };
    }
    return { system, messages, maxTokens: 8192 };
  },

  resolveConflict(input: { path: string; ours: string; theirs: string; base?: string; oursLabel: string; theirsLabel: string }): Prompt {
    return {
      system:
        'You resolve git merge conflicts. Return ONLY the merged code for the conflicting block (no markers, no fences), ' +
        'then a line "---EXPLANATION---" and one or two sentences explaining the choice, in the language of the code comments or Spanish by default.',
      messages: [
        {
          role: 'user',
          content: `File: ${input.path}\n\nOURS (${input.oursLabel}):\n${input.ours}\n\nTHEIRS (${input.theirsLabel}):\n${input.theirs}${input.base !== undefined ? `\n\nBASE:\n${input.base}` : ''}`,
        },
      ],
      maxTokens: 4096,
    };
  },
};

/** Convierte la salida del modelo en { summary, body }. */
export function parseCommitSuggestion(raw: string): { summary: string; body: string } {
  const text = raw
    .replace(/```[a-z]*\n?/gi, '')
    .replace(/```/g, '')
    .trim();
  const lines = text.split('\n');
  while (lines.length && !lines[0]!.trim()) lines.shift();
  let summary = (lines.shift() ?? '').trim();
  summary = summary.replace(/^(commit message|mensaje de commit)\s*:\s*/i, '').replace(/^["'`]+|["'`]+$/g, '').trim();
  const body = lines.join('\n').trim().replace(/^["'`]+|["'`]+$/g, '').trim();
  return { summary, body };
}

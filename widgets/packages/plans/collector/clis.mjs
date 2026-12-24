// Grok and MiniMax: accounts read through the provider's own command-line app, which keeps the
// sign-in. Nothing here sees a credential, and no request to a model is made.
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';

const WEEK = 10080, OUTPUT_LIMIT = 256 * 1024;

const iso = ms => Number.isFinite(ms) && ms > 0 && ms < 8.64e15 ? new Date(ms).toISOString() : null;
const minutesBetween = (start, end) => {
  const minutes = Math.round((end - start) / 60000);
  return minutes > 0 ? minutes : null;
};

/**
 * One answer from `grok agent stdio`, the mode Grok Build documents for other programs.
 * `x.ai/billing` is what Grok's own /usage screen reads; extension methods carry a leading
 * underscore on the wire. No session is created, so no prompt can run.
 */
export function askGrok(binary, {env, cwd, timeout = 20000} = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn(binary, ['agent', 'stdio'], {env, cwd, stdio: ['pipe', 'pipe', 'ignore']});
    let size = 0, done = false;
    const finish = (error, value) => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      lines.close();
      child.stdin.destroy();
      child.kill();
      // An agent that ignores the first signal must not outlive the read.
      const hard = setTimeout(() => child.kill('SIGKILL'), 2000);
      child.once('exit', () => clearTimeout(hard));
      if (error) reject(error); else resolve(value);
    };
    const send = message => child.stdin.write(JSON.stringify({jsonrpc: '2.0', ...message}) + '\n');
    const lines = createInterface({input: child.stdout});
    const timer = setTimeout(() => finish(Error('timeout')), timeout);
    child.on('error', finish);
    child.on('exit', () => finish(Error('exited')));
    child.stdin.on('error', () => {});
    child.stdout.on('data', chunk => { size += chunk.length; if (size > OUTPUT_LIMIT) finish(Error('too much output')); });
    lines.on('line', line => {
      let message;
      try { message = JSON.parse(line); } catch { return; }
      if (message?.method || ![1, 2].includes(message?.id)) return;
      if (message.error) return finish(Object.assign(Error('refused'), {rpc: message.error}));
      if (message.id === 1) send({id: 2, method: '_x.ai/billing', params: {}});
      else finish(null, message.result?.result ?? message.result);
    });
    send({id: 1, method: 'initialize', params: {protocolVersion: 1,
      clientCapabilities: {fs: {readTextFile: false, writeTextFile: false}, terminal: false}}});
  });
}

/** Grok's one shared allowance, as [label, used, reset, minutes] rows for `limit`. */
export function grokRows(billing) {
  const c = billing?.config;
  if (!c) return [];
  const start = Date.parse(c.currentPeriod?.start ?? c.billingPeriodStart), end = Date.parse(c.currentPeriod?.end ?? c.billingPeriodEnd);
  // Older replies give an amount and a budget instead of a percentage. A period without either is unknown, not zero.
  const used = Number.isFinite(c.creditUsagePercent) ? c.creditUsagePercent
    : c.monthlyLimit?.val > 0 && c.used ? (c.used.val ?? 0) / c.monthlyLimit.val * 100 : null;
  if (used === null) return [];
  const type = String(c.currentPeriod?.type || ''), length = minutesBetween(start, end);
  const weekly = type.endsWith('WEEKLY') || length === WEEK;
  return [[weekly ? 'Weekly' : type.endsWith('MONTHLY') || length > 27 * 1440 ? 'Monthly' : 'Allowance', used, iso(end), weekly ? WEEK : length]];
}

/** Why Grok refused: not signed in, or something that may pass. */
export function grokRefusal(error) {
  const text = JSON.stringify(error?.rpc ?? '');
  return /auth|log ?in|unauthenticated/i.test(text) ? 'signedOut' : 'error';
}

/** Percent of a MiniMax window used. The reported count is what's left, unless the percentage says otherwise. */
function minimaxUsed(m, prefix) {
  const left = m[prefix + '_remaining_percent'], total = m[prefix + '_total_count'], count = m[prefix + '_usage_count'];
  if (Number.isFinite(left)) return 100 - left;
  return total > 0 && count >= 0 && count <= total ? 100 - count / total * 100 : null;
}

/**
 * MiniMax's text allowance from `mmx quota show --output json`. The reply also lists speech, image
 * and video quotas, which are separate and would hide the one that coding uses.
 */
export function minimaxRows(reply) {
  const models = Array.isArray(reply?.model_remains) ? reply.model_remains : [];
  const m = models.find(x => /^(general|minimax-m)/i.test(x?.model_name || ''));
  if (!m) return [];
  const rows = [], five = minutesBetween(m.start_time, m.end_time);
  // Status 3 means the window has no limit, or isn't part of the plan.
  if (m.current_interval_status !== 3) rows.push([null, minimaxUsed(m, 'current_interval'), iso(m.end_time), five]);
  if (m.current_weekly_status !== 3) rows.push(['Weekly', minimaxUsed(m, 'current_weekly'), iso(m.weekly_end_time), WEEK]);
  return rows.filter(r => r[1] !== null);
}

/** What `mmx`'s documented exit codes mean for the account. */
export function minimaxRefusal(error) {
  return error?.code === 3 ? 'signedOut' : error?.code === 4 ? 'limited' : 'error';
}

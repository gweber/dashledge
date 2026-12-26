import test from 'node:test';
import assert from 'node:assert/strict';
import {catalogGroups, installed} from '../ui/widget-catalog.js';

test('Slack is not offered, and its group goes with it', () => {
  const config = {pages: [], sources: [], plugins: []};
  assert.equal(installed(config, 'slackmentions'), false);
  assert.equal(installed(config, 'clock'), true);
  assert.ok(!catalogGroups(config).some(([name]) => name === 'Slack'));
});

import test from 'node:test';
import assert from 'node:assert/strict';
import {catalogGroups, installed} from '../ui/widget-catalog.js';

test('what this fork leaves out is not offered, and an empty group goes with it', () => {
  const config = {pages: [], sources: [], plugins: []};
  for (const kind of ['slackmentions', 'rundmd', 'markets', 'shortcuts', 'parallels']) assert.equal(installed(config, kind), false, kind);
  assert.equal(installed(config, 'clock'), true);
  assert.ok(!catalogGroups(config).some(([name]) => name === 'Slack' || name === 'Finance'));
});

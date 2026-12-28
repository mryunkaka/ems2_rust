import assert from 'node:assert/strict';
import { needsIdChoice } from '../resources/js/lib/pharmacy-choice.ts';
const buyers = [{ citizen_id: 'ABC1234' }, { citizen_id: 'ABC1234L' }];
assert.equal(needsIdChoice(buyers, 'ABC1234'), true);
assert.equal(needsIdChoice(buyers, 'ABC1234L'), false);
assert.equal(needsIdChoice(buyers.slice(0,1), 'ABC1234'), false);
assert.equal(needsIdChoice(buyers, 'ABC'), false);

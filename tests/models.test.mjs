import { test } from 'node:test';
import assert from 'node:assert/strict';
import { brand, defaultLook, effortFor, enabled, keyFor, look, manualModel, modelKey, priced, remote } from '../ui/lib/models.ts';

const near = { id:'near', name:'Model host', kind:'api', base:'https://example.invalid/v1' };
const codex = { id:'codex', name:'Subscription', kind:'codex', base:'' };
const claude = { id:'claude', name:'Subscription', kind:'claude', base:'' };
test('logos come from the backend identity, including on an aggregator', () => {
  for (const [id, logo] of [
    ['deepseek-ai/DeepSeek-V4.1-Flash-private','deepseek'],['moonshotai/Kimi-K2.5','kimi'],
    ['moonshot-v1-8k','moonshot'],['openai/gpt-oss-20b','openai'],['o3-mini','openai'],
    ['anthropic/claude-opus','claude'],['unknown-model','generic'],
  ]) {
    const m = { ...manualModel(near,id,[]), label:'ChatGPT', id:'local' };
    assert.equal(brand(m,near),logo);
    assert.equal(remote(m),id);
    assert.equal(brand({ ...m, logo:'mistral' },near),'mistral');
  }
  assert.equal(brand({ id:'v1', owner:'deepseek-ai', label:'Custom' },near),'deepseek');
  assert.equal(brand(undefined,codex),'openai');
  assert.equal(brand(undefined,claude),'claude');
  assert.equal(brand({ id:'v1', label:'DeepSeek' },near),'generic');
});
test('an exact ID is local to one connection and hidden by default only when explicitly disabled', () => {
  const m = manualModel(near, ' vendor/private ', []);
  assert.equal(remote(m),'vendor/private');
  assert.notEqual(modelKey(codex,remote(m),[]),m.id);
  assert.notEqual(modelKey(near,remote(m),[m]),m.id);
  assert.equal(enabled({ id:'legacy' }),true);
  assert.equal(enabled({ ...m,enabled:false }),false);
  assert.equal(priced(m),false);
  assert.equal(priced({ ...m,price_in:.3,priced:null }),true);
  assert.equal(keyFor('near'),'near-api-key');
  assert.notEqual(keyFor('near'),keyFor('near-other'));
});
test('reasoning controls never reuse levels from the previous model', () => {
  const m = manualModel(near,'private',[]);
  assert.equal(effortFor(m,'high'),'');
  assert.equal(effortFor({...m,reasoning:'thinking',efforts:['off','on']},'xhigh'),'on');
  assert.equal(effortFor({...m,reasoning:'effort',efforts:['low','medium']},'xhigh'),'medium');
  assert.equal(effortFor({...m,reasoning:'effort',efforts:['none','low']},'none'),'none');
});
test('invalid imported artwork, custom colour and remote image values never replace local defaults', () => {
  const value = look({ artwork:'unsupported', transparency:500, owl:'url(https://example.invalid)', avatar:'https://example.invalid/a.png' });
  assert.equal(value.avatar,'');
  assert.equal(value.artwork,defaultLook.artwork);
  assert.equal(value.owl,defaultLook.owl);
  assert.equal(value.transparency,60);
});

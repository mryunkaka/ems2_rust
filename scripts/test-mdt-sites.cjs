const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');
const read = name => fs.readFileSync(path.join(__dirname, '../extensions/ems2-mdt', name + '.js'), 'utf8');
const prod = 'https://roxwoodhospitalime.my.id';
const test = 'https://ems2-rust.saijaan.my.id';
const noop = () => {};
async function exercise(source, found, navigate = false) {
    const posts = [];
    const browser = {
        runtime: { onStartup: { addListener: noop }, onMessage: { addListener: noop } },
        alarms: { create: noop, onAlarm: { addListener: noop } },
        action: { setTitle: noop, setBadgeText: noop },
        storage: { session: { get: async () => ({}), set: noop } },
        tabs: {
            query: async ({url}) => [{id: new URL(url).origin, url: url.replace('*', url.includes('imeroleplay') ? 'profile-search' : '')}],
            get: async () => ({status: 'complete', url: 'https://mdt.imeroleplay.com/profile/QATEST09'}),
        },
        scripting: {executeScript: async ({target:{tabId},func,args}) => {
            if (func.name === 'searchVisibleProfile') return [{result:found || 'empty'}];
            if (func.name === 'readProfile') return [{result:{citizen_id:'QATEST09',name:'Fixture'}}];
            const origin = navigate && func.name === 'save' ? prod : tabId;
            const result = await vm.runInNewContext('('+func.toString()+')(...args)', {
                args, location: {origin, pathname:'/dashboard'},
                document: {querySelector: () => ({textContent:JSON.stringify({props:{
                    hospital:'roxwood',can_switch_hospital:true,current_account:{id:5},logout_csrf:'fixture',
                }})})},
                fetch: async url => {
                    if (!url.endsWith('mdt-next')) posts.push([origin,url.split('/').pop()]);
                    return {ok:true,json:async()=>({id:origin===source?'QATEST09':null,saved:true})};
                },
            });
            return [{result}];
        }},
    };
    const code = read('profile')+'\n'+read('background').replace(/tick\(\);\s*$/, 'processOne()');
    await vm.runInNewContext(code,{browser,URL,setInterval:noop,setTimeout:f=>f()});
    assert.deepEqual(posts,navigate ? [] : [[source,found?'mdt-profile':'check']]);
}
(async()=>{
    for (const origin of [prod,test]) for (const found of [true,false]) await exercise(origin,found);
    await exercise(test,true,true);
    await exercise(test,false,true);
    console.log('6/6 MDT destination checks passed');
})();

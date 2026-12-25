#!/usr/bin/env node
// Compare statically identifiable fetch calls with registered application routes.
const fs = require('node:fs');
const path = require('node:path');
const parser = require('@babel/parser');
const traverse = require('@babel/traverse').default;
const root = path.resolve(__dirname, '..');
const source = process.argv[2];
if (!source) throw new Error('Provide the EMS2 source root');

function files(directory) {
    return fs.readdirSync(directory, { withFileTypes: true }).flatMap(entry => {
        const name = path.join(directory, entry.name);
        if (entry.isDirectory()) return ['vendor', 'node_modules', '.git'].includes(entry.name) ? [] : files(name);
        return /\.(php|js)$/.test(name) ? [name] : [];
    });
}
function literalPrefix(node) {
    if (!node) return null;
    if (node.type === 'StringLiteral') return node.value;
    if (node.type === 'TemplateLiteral') {
        let prefix = node.quasis[0]?.value.cooked || '';
        for (let i = 0; i < node.expressions.length; i++) {
            const expression = literalPrefix(node.expressions[i]);
            if (expression === null) break;
            prefix += expression + (node.quasis[i + 1]?.value.cooked || '');
        }
        return prefix;
    }
    if (node.type === 'BinaryExpression' && node.operator === '+') return literalPrefix(node.left);
    if (node.type === 'CallExpression' && node.callee.type === 'MemberExpression' &&
        node.callee.property.name === 'emsUrl') return literalPrefix(node.arguments[0]);
    return null;
}
// Resolve immutable local bindings used to build request URLs.
function requestPrefix(expression, seen = new Set(), globals = new Map()) {
    if (!expression?.node) return null;
    const node = expression.node;
    if (node.type === 'Identifier') {
        const binding = expression.scope.getBinding(node.name);
        if (!binding) return globals.get(node.name) ?? null;
        if (!binding.constant || seen.has(binding) || !binding.path.isVariableDeclarator()) return null;
        return requestPrefix(binding.path.get('init'), new Set([...seen, binding]), globals);
    }
    if (node.type === 'StringLiteral') return node.value;
    if (node.type === 'BinaryExpression' && node.operator === '+') {
        const left = requestPrefix(expression.get('left'), seen, globals);
        if (left === null) return null;
        const right = requestPrefix(expression.get('right'), seen, globals);
        return right === null ? left : left + right;
    }
    if (node.type === 'TemplateLiteral') {
        let prefix = node.quasis[0]?.value.cooked || '';
        for (const [index, part] of expression.get('expressions').entries()) {
            const value = requestPrefix(part, seen, globals);
            if (value === null) return prefix || null;
            prefix += value + (node.quasis[index + 1]?.value.cooked || '');
        }
        return prefix;
    }
    if (node.type === 'ConditionalExpression') {
        const yes = requestPrefix(expression.get('consequent'), seen, globals);
        const no = requestPrefix(expression.get('alternate'), seen, globals);
        if (!yes || !no) return null;
        const a = yes.split(/[?#]/)[0], b = no.split(/[?#]/)[0];
        return a === b || (a.startsWith('/') && a.split('/').at(-1) === b) ? yes : null;
    }
    if (node.type === 'NewExpression' && node.callee.name === 'URL') {
        return requestPrefix(expression.get('arguments')[0], seen, globals);
    }
    if (node.type === 'CallExpression' && node.callee.type === 'MemberExpression') {
        const method = node.callee.property.name;
        if (method === 'emsUrl') return requestPrefix(expression.get('arguments')[0], seen, globals);
        if (method === 'toString') return requestPrefix(expression.get('callee.object'), seen, globals);
    }
    return null;
}
function methodOf(options) {
    if (!options) return 'GET';
    if (options.type !== 'ObjectExpression') return null;
    for (const property of options.properties) {
        if (property.type === 'SpreadElement') return null;
        if ((property.key?.name || property.key?.value || '').toLowerCase() === 'method') {
            return property.value.type === 'StringLiteral' ? property.value.value.toUpperCase() : null;
        }
    }
    return 'GET';
}
const routes = new Map();
for (const file of ['web.rs', 'api.rs']) {
    const content = fs.readFileSync(path.join(root, 'src/routes', file), 'utf8');
    for (const match of content.matchAll(/\.(get|post|put|patch|delete)\(\s*"([^"]+)"/g)) {
        const url = (file === 'api.rs' ? '/api' : '') + match[2];
        if (!routes.has(url)) routes.set(url, new Set());
        routes.get(url).add(match[1].toUpperCase());
    }
}
// Legacy page aliases are registered by the router's PAGES loop.
const legacyPages = fs.readFileSync(path.join(root, 'src/http/handlers/legacy_dashboard.rs'), 'utf8');
for (const match of legacyPages.matchAll(/\(\s*"([^"]+\.php)"\s*,\s*"[^"]+"\s*,?\s*\)/g)) {
    if (!routes.has(match[1])) routes.set(match[1], new Set());
    routes.get(match[1]).add('GET');
}
const excluded = new Set(['/actions/get_farmasi_quiz_state.php', '/actions/submit_farmasi_quiz_answer.php',
    '/actions/finish_farmasi_quiz_session.php']);
const mismatches = [], unknown = new Set();
const dynamicFetches = new Map();
const unresolvedCalls = [];
const classifiedCalls = [];

function forwardingHelper(call, argument) {
    if (!call.get || argument?.type !== 'Identifier') return false;
    const parent = call.getFunctionParent();
    return parent?.isFunctionDeclaration() && parent.node.id?.name === 'safeFetchJSON' &&
        parent.node.params[0]?.type === 'Identifier' && parent.node.params[0].name === argument.name &&
        call.scope.getBinding(argument.name)?.path.node === parent.node.params[0];
}

function storedImage(call, argument, content) {
    if (!call.get || argument?.type !== 'MemberExpression' || argument.computed ||
        argument.object.type !== 'Identifier' || argument.property.name !== 'image') return false;
    const binding = call.scope.getBinding(argument.object.name);
    return binding?.constant && binding.path.isVariableDeclarator() &&
        binding.path.node.init?.type === 'CallExpression' &&
        binding.path.node.init.callee.name === 'loadFromLocalStorage' &&
        /function\s+loadFromLocalStorage\s*\(/.test(content) &&
        /localStorage\.getItem\s*\(/.test(content) &&
        /function\s+saveToLocalStorage\s*\(/.test(content) &&
        /\.readAsDataURL\s*\(/.test(content);
}

function pollingForward(call, argument) {
    if (!call.get || argument?.type !== 'MemberExpression' || argument.computed ||
        argument.object.type !== 'Identifier' || argument.property.name !== 'url') return false;
    const parent = call.findParent(p => p.isFunctionDeclaration() && p.node.id?.name === 'createPollingTask');
    return parent &&
        parent.node.params[0]?.type === 'Identifier' && parent.node.params[0].name === argument.object.name &&
        call.scope.getBinding(argument.object.name)?.path.node === parent.node.params[0];
}
const datasetUrls = new Map();
for (const directory of ['dashboard', 'partials']) {
    for (const file of files(path.join(source, directory))) {
        const content = fs.readFileSync(file, 'utf8');
        for (const match of content.matchAll(/data-(submit|worker|status)-url\s*=\s*["']([^\n]*?\/[\w-]+\.php)(?:\?[^\n]*?)?/gi)) {
            const url = match[2].match(/\/[\w-]+\/[\w.-]+\.php/)?.[0];
            if (!url) continue;
            const key = match[1].toLowerCase() + 'Url';
            if (!datasetUrls.has(key)) datasetUrls.set(key, new Set());
            datasetUrls.get(key).add(url);
        }
    }
}
let checkedDatasetFetch = 0, checkedWrapperFetch = 0, checkedPolling = 0;
let checkedFetch = 0, checkedForms = 0;
for (const directory of ['dashboard', 'partials', 'assets', 'auth', 'public']) {
    for (const file of files(path.join(source, directory))) {
        const content = fs.readFileSync(file, 'utf8');
        for (const match of content.matchAll(/<form\b[^>]*>/gi)) {
            let action = match[0].match(/\baction\s*=\s*["'](\/(?:actions|ajax|api|auth|dashboard|public)\/[\w.-]+\.php)(?:\?[^"']*)?["']/i)?.[1];
            if (!action && directory === 'public' && file.endsWith('.php')) {
                const relative = match[0].match(/\baction\s*=\s*["']([\w.-]+\.php)(?:\?[^"']*)?["']/i)?.[1];
                if (relative) action = '/public/' + relative;
                else if (!/\baction\s*=/i.test(match[0]) && path.basename(file) !== 'realtime_chat_embed.php')
                    action = '/public/' + path.basename(file);
            }
            if (!action || excluded.has(action)) continue;
            const method = (match[0].match(/\bmethod\s*=\s*["'](\w+)["']/i)?.[1] || 'GET').toUpperCase();
            checkedForms++;
            const registered = routes.get(action);
            if (!registered?.has(method)) mismatches.push({ url: action, method, registered: [...(registered || [])],
                source: path.relative(source, file), kind: 'form' });
        }
        const globals = new Map();
        for (const match of content.matchAll(/(?:const|let|var)\s+(\w+)\s*=\s*<\?=[\s\S]*?\?>/g)) {
            const url = match[0].match(/['"]((?:\/|[\w-]+\.php)[^'"]*\.php[^'"]*|[\w-]+\.php[^'"]*)['"]/i)?.[1];
            if (url) globals.set(match[1], url.startsWith('/') ? url : '/' + path.dirname(path.relative(source, file)) + '/' + url);
        }
        const scripts = file.endsWith('.js') ? [content] : [...content.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/gi)].map(m => m[1]);
        for (const script of scripts) {
            const clean = script.replace(/<\?[\s\S]*?\?>/g, (php, offset) => {
                const url = php.match(/['"](\/(?:actions|ajax|api|auth|dashboard|public)\/[\w.-]+\.php(?:\?[^'"]*)?)['"]/i)?.[1];
                if (!url) {
                    const relative = php.match(/json_encode\(\s*['"]([\w-]+\.php\??)['"]/i)?.[1];
                    if (!relative) return 'null';
                    const base = '/' + path.dirname(path.relative(source, file)) + '/';
                    return JSON.stringify(base + relative);
                }
                const embedded = /['"]/.test(script[offset - 1] || '');
                return embedded ? url : JSON.stringify(url);
            });
            const calls = [];
            try {
                const ast = parser.parse(clean, { sourceType: 'unambiguous', errorRecovery: true, plugins: ['jsx'] });
                traverse(ast, { CallExpression(call) { calls.push(call); } });
            } catch {
                for (const match of clean.matchAll(/\bfetch\s*\(/g)) {
                    let end = clean.indexOf(')', match.index);
                    let parsed = false;
                    while (end !== -1 && end - match.index < 12000) {
                        try {
                            const node = parser.parseExpression(clean.slice(match.index, end + 1));
                            if (node.type === 'CallExpression') { calls.push({ node }); parsed = true; break; }
                        } catch {}
                        end = clean.indexOf(')', end + 1);
                    }
                    if (!parsed) unknown.add('Unparsed fetch: ' + path.relative(source, file));
                }
            }
            for (const call of calls) {
                const node = call.node;
                const polling = node.callee.type === 'MemberExpression' && node.callee.property?.name === 'createPollingTask';
                if (polling && node.arguments[0]?.type === 'ObjectExpression' && call.get) {
                    const config = call.get('arguments')[0];
                    const properties = config.get('properties');
                    const urlProperty = properties.find(p => p.node.type === 'ObjectProperty' && (p.node.key.name || p.node.key.value) === 'url');
                    const options = properties.find(p => p.node.type === 'ObjectProperty' && (p.node.key.name || p.node.key.value) === 'fetchOptions');
                    const prefix = urlProperty ? requestPrefix(urlProperty.get('value'), new Set(), globals) : null;
                    const method = options ? methodOf(options.node.value) : 'GET';
                    const url = prefix?.split(/[?#]/)[0];
                    if (url && !excluded.has(url)) {
                        checkedPolling++;
                        const registered = routes.get(url);
                        if (!method) unknown.add('Polling method: ' + url);
                        else if (!registered?.has(method)) mismatches.push({ url, method, registered: [...(registered || [])],
                            source: path.relative(source, file), kind: 'polling' });
                    } else if (!url) unknown.add('Polling URL: ' + path.relative(source, file));
                    continue;
                }
                const calleeName = node.callee.type === 'Identifier' ? node.callee.name : null;
                const aliasBinding = calleeName && call.get ? call.scope.getBinding(calleeName) : null;
                const wrapperAlias = calleeName === 'fetchJson' && aliasBinding?.constant &&
                    aliasBinding.path.isVariableDeclarator() &&
                    aliasBinding.path.get('init').toString().includes('safeFetchJSON');
                if ((calleeName === 'safeFetchJSON' || wrapperAlias) && call.get) {
                    const prefix = requestPrefix(call.get('arguments')[0], new Set(), globals);
                    const url = prefix?.split(/[?#]/)[0];
                    if (!url) {
                        if (pollingForward(call, node.arguments[0])) {
                            classifiedCalls.push({ source: path.relative(source, file), kind: 'polling_forward' });
                        } else {
                            unresolvedCalls.push({ source: path.relative(source, file),
                                expression: 'wrapper:' + (node.arguments[0]?.type || 'missing'),
                                method: methodOf(node.arguments[1]) });
                        }
                    }
                    if (url && !excluded.has(url)) {
                        checkedWrapperFetch++;
                        const method = methodOf(node.arguments[1]);
                        const registered = routes.get(url);
                        if (!method) unknown.add('Wrapper method: ' + url);
                        else if (!registered?.has(method)) mismatches.push({ url, method, registered: [...(registered || [])],
                            source: path.relative(source, file), kind: 'wrapper' });
                    }
                    continue;
                }
                if (node.callee.type !== 'Identifier' || !['fetch', 'safeFetchJSON'].includes(node.callee.name)) continue;
                const argument = node.arguments[0];
                if (node.callee.name === 'fetch' && (forwardingHelper(call, argument) || storedImage(call, argument, content))) {
                    classifiedCalls.push({
                        source: path.relative(source, file),
                        kind: forwardingHelper(call, argument) ? 'forwarded_request' : 'browser_storage_image',
                    });
                    continue;
                }
                const datasetKey = argument?.type === 'MemberExpression' &&
                    argument.object?.type === 'MemberExpression' &&
                    argument.object.property?.name === 'dataset' ? argument.property?.name : null;
                if (datasetKey && datasetUrls.has(datasetKey)) {
                    const method = methodOf(node.arguments[1]);
                    if (!method) unknown.add('Dataset method: ' + datasetKey);
                    else for (const url of datasetUrls.get(datasetKey)) {
                        checkedDatasetFetch++;
                        const registered = routes.get(url);
                        if (!registered?.has(method)) mismatches.push({ url, method, registered: [...(registered || [])],
                            source: path.relative(source, file), kind: 'dataset' });
                    }
                    continue;
                }
                const prefix = call.get ? (requestPrefix(call.get('arguments')[0], new Set(), globals) ?? literalPrefix(node.arguments[0])) : literalPrefix(node.arguments[0]);
                const url = prefix === '' && file.endsWith('.php')
                    ? '/' + path.relative(source, file).replaceAll(path.sep, '/')
                    : prefix?.split(/[?#]/)[0];
                if (prefix === null) {
                    const sourceFile = path.relative(source, file);
                    dynamicFetches.set(sourceFile, (dynamicFetches.get(sourceFile) || 0) + 1);
                    unresolvedCalls.push({ source: sourceFile, expression: argument?.type === 'Identifier'
                        ? argument.name : argument?.type || 'missing', method: methodOf(node.arguments[1]) });
                }
                if (url && /^\/(actions|ajax|api|auth|dashboard|public)\/[\w.-]+\.php$/.test(url) && !excluded.has(url)) {
                    const method = methodOf(node.arguments[1]);
                    if (!method) unknown.add(url);
                    else {
                        if (node.callee.name === 'safeFetchJSON') checkedWrapperFetch++;
                        else checkedFetch++;
                        const registered = routes.get(url);
                        if (!registered?.has(method)) mismatches.push({ url, method, registered: [...(registered || [])],
                            source: path.relative(source, file) });
                    }
                }
            }
        }
    }
}
console.log(JSON.stringify({ checkedFetch, checkedDatasetFetch, checkedWrapperFetch, checkedPolling, checkedForms, unknownMethods: [...unknown].sort(), mismatches,
    classifiedCalls, unresolvedCalls,
    dynamicFetches: Object.fromEntries([...dynamicFetches].sort((a, b) => b[1] - a[1])) }, null, 2));
process.exitCode = mismatches.length || unknown.size || unresolvedCalls.length ? 1 : 0;

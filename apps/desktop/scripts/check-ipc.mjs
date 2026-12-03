// Source-level contract guard; no native commands are executed.
import { readFileSync, readdirSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';

const desktop = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const read = path => readFileSync(join(desktop, path), 'utf8');
const main = read('src-tauri/src/main.rs');
const handlers = main.match(/invoke_handler\(tauri::generate_handler!\[([\s\S]*?)\]\)/);
if (!handlers) throw new Error('Tauri command registry not found');
const registered = new Set(handlers[1].split(',').map(s => s.trim()).filter(Boolean).map(s => s.split('::').at(-1)));
const diagnostic = read('src-tauri/src/diagnostic_log.rs').match(/fn allowed\(s: &str\) -> bool \{([\s\S]*?)\n\}/);
if (!diagnostic) throw new Error('Diagnostic command allowlist not found');
const logged = new Set([...diagnostic[1].matchAll(/"([a-z_]+)"/g)].map(m => m[1]));
const problems = [];
for (const command of registered) {
  if (!command.startsWith('diagnostic_') && !logged.has(command)) problems.push('Missing diagnostic allowlist: '+command);
}
for (const command of logged) {
  if (!registered.has(command) && !['frontend','application'].includes(command)) problems.push('Stale diagnostic allowlist: '+command);
}

function sources(dir) {
  return readdirSync(dir, {withFileTypes:true}).flatMap(entry => {
    const path = join(dir,entry.name);
    return entry.isDirectory() ? sources(path) : /\.tsx?$/.test(path) && !/\.test\.tsx?$/.test(path) ? [path] : [];
  });
}
function names(node) {
  if (!node) return null;
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return [node.text];
  if (ts.isParenthesizedExpression(node) || ts.isAsExpression(node)) return names(node.expression);
  if (ts.isConditionalExpression(node)) {
    const a=names(node.whenTrue), b=names(node.whenFalse);
    return a && b ? [...a,...b] : null;
  }
  return null;
}
const used=new Set();
for (const file of sources(join(desktop,'src'))) {
  const source=ts.createSourceFile(file,readFileSync(file,'utf8'),ts.ScriptTarget.Latest,true);
  const aliases=new Set();
  for (const statement of source.statements) {
    if (!ts.isImportDeclaration(statement) || !ts.isStringLiteral(statement.moduleSpecifier)) continue;
    const module=statement.moduleSpecifier.text;
    if (!module.endsWith('/logged-invoke') && module!=='@tauri-apps/api/core') continue;
    const binding=statement.importClause?.namedBindings;
    if (!binding || !ts.isNamedImports(binding)) continue;
    for (const item of binding.elements) if ((item.propertyName??item.name).text==='invoke') aliases.add(item.name.text);
  }
  function visit(node) {
    if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && aliases.has(node.expression.text)) {
      const commands=names(node.arguments[0]);
      const line=source.getLineAndCharacterOfPosition(node.getStart()).line+1;
      if (!commands) {
        // Only the central wrapper is permitted to forward dynamic commands.
        if (!file.endsWith('logged-invoke.ts')) problems.push(file+':'+line+' dynamic IPC command requires explicit review');
      } else {
        for (const command of commands) {
          used.add(command);
          if (!registered.has(command)) problems.push(file+':'+line+' unregistered IPC command '+command);
        }
      }
    }
    ts.forEachChild(node,visit);
  }
  visit(source);
}
if (!used.size) problems.push('No frontend IPC commands detected');
if (problems.length) {
  console.error(problems.join('\n'));
  process.exitCode=1;
} else {
  console.log('IPC source contract: '+used.size+' referenced commands; '+registered.size+' registered; diagnostic allowlist consistent.');
}
// This is not payload/DTO validation, runtime IPC verification or a Rust parser.

import { spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { readFileSync, mkdirSync, mkdtempSync, copyFileSync, writeFileSync, rmSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

if (process.platform !== 'darwin') throw new Error('This fixture requires macOS 14+.');
const run = randomUUID();
// A dedicated bundle gives WebKit's synthetic CryptoKeys their own identity,
// avoiding consent against the owner's installed app when testing a bare binary.
const bundleRoot=mkdtempSync(join(tmpdir(),'appterisk-native-fixture-'));
const bundle=join(bundleRoot,'Appterisk Native Fixture.app');
const contents=join(bundle,'Contents');
mkdirSync(join(contents,'MacOS'),{recursive:true});
const executable=join(contents,'MacOS','NativeFixture');
copyFileSync(resolve('src-tauri/target/debug/appterisk-messenger'),executable);
writeFileSync(join(contents,'Info.plist'),`<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd"><plist version="1.0"><dict><key>CFBundleExecutable</key><string>NativeFixture</string><key>CFBundleIdentifier</key><string>com.appterisk.fixture.${run}</string><key>CFBundleName</key><string>Appterisk Native Fixture</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleVersion</key><string>1</string><key>NSHighResolutionCapable</key><true/></dict></plist>`);
const signing=spawnSync('codesign',['--force','--sign','-',bundle],{encoding:'utf8'});
if(signing.status!==0)throw new Error('Cannot sign isolated native fixture bundle');
try {
const root = join(homedir(), 'Library/Application Support/com.appterisk.messenger/diagnostic-runs', run);
const downloadRun=spawnSync(executable,['--macos-isolation-diagnostic','0','--macos-downloads-only',run],{timeout:60_000,killSignal:'SIGKILL',encoding:'utf8'});
if(downloadRun.error||downloadRun.status!==0)throw new Error(`Native download fixture failed: ${downloadRun.error?.message??downloadRun.stderr}`);
const downloads=JSON.parse(readFileSync(join(root,'downloads.json'),'utf8'));
if(!downloads.pass)throw new Error('Native downloads failed');
console.log('PASS: native HTTP/blob downloads, duplicate protection and interrupted cleanup');
for (let phase = 0; phase <= 3; phase++) {
  const result = spawnSync(executable, ['--macos-isolation-diagnostic', String(phase), ...(process.env.APPTERISK_MACOS_PROVIDER_SMOKE === '1' ? ['--macos-provider-smoke'] : []), run], { timeout: 120_000, killSignal: 'SIGKILL', encoding: 'utf8' });
  if (result.error || result.status !== 0) {
    let detail = result.error?.message ?? result.stderr;
    try { detail = JSON.parse(readFileSync(join(root, `phase-${phase}.json`), 'utf8')).error ?? detail; } catch { /* No report if startup failed. */ }
    throw new Error(`Native fixture phase ${phase} failed: ${detail}`);
  }
  const report = JSON.parse(readFileSync(join(root, `phase-${phase}.json`), 'utf8'));
  if (!report.pass || !report.accountManager || Object.keys(report.stores ?? {}).length !== 3) throw new Error(`Storage checks failed: ${JSON.stringify(report)}`);
  console.log(`PASS: three independent stores, phase ${phase}${phase === 0 ? ' (seed)' : ' (full restart)'}`);
}
console.log(`Synthetic evidence: ${root}`);

} finally { rmSync(bundleRoot,{recursive:true,force:true}); }

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createStudioApi, STUDIO_COMMANDS, studioApi } from './studioApi.ts';
import type { StudioTransport } from './studioApi.ts';

test('the main desktop window grants the Studio key destination picker its native save command', () => {
  const capability = JSON.parse(readFileSync(new URL('../../src-tauri/capabilities/default.json', import.meta.url), 'utf8'));
  assert.ok(capability.windows.includes('main'));
  assert.ok(capability.permissions.includes('dialog:allow-save'));
});

test('createStudioApi dispatches exact fusion_studio_* commands with request envelope', async () => {
  const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const transport: StudioTransport = {
    invoke: async <T>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      return {} as T;
    }
  };
  const api = createStudioApi(transport);

  const initReq = { dir: './src', id: 'tool', title: 'Tool', template: 'portable-tool' as const, force: false };
  const keygenReq = { out: '../tool.pem' };
  const inspectReq = { file: './tool.exe', archive: 'raw' as const, rawPath: 'tool.exe', criticalFiles: [], autoMainExecutable: false };
  const packReq = { recipe: './fusion.recipe.json', out: './dist', signingKey: '../tool.pem', fetchExternal: false, externalCache: null };
  const testReq = {
    sourceDir: './dist',
    packageId: null,
    buildProfile: null,
    controlsProfile: null,
    externalCache: null,
    allowNetwork: false,
    approveEnv: [],
    localBases: {},
    userFiles: {},
    rawPaths: {}
  };
  const publishReq = { sourceDir: './dist', out: './site', publicUrl: 'https://owner.github.io/tool/', title: null };
  const inspectFolderReq = { dir: 'F:/Games/GTAIV' };
  const quickBuildReq = {
    mode: 'game-modpack' as const,
    projectDir: 'F:/FusionStudio/gta4',
    packageId: 'gta4',
    title: 'GTA IV',
    version: '1.0.0',
    summary: null,
    maintainer: null,
    sourceFolder: 'F:/Games/GTAIV',
    executable: 'GTAIV.exe',
    modFolder: null,
    userFilePrompt: null,
    signingKeyPath: 'F:/FusionKeys/gta4.pem',
    publicUrl: null,
    runCleanTest: true
  };

  const openFolderReq = { path: 'F:/FusionStudio/gta4' };
  const deleteProjectReq = { projectDir: 'F:/FusionStudio/gta4' };
  const publishProjectReq = {
    projectDir: 'F:/FusionStudio/gta4',
    publicUrl: 'https://blessdevhq.github.io/fusion-gta4-source/',
    signingKeyPath: 'F:/FusionKeys/gta4.pem',
    store: 'steam' as const,
    appId: '12210',
    runCleanTest: true
  };
  const deviceStartReq = { clientId: 'Iv1.1234567890', openBrowser: true };
  const devicePollReq = { clientId: 'Iv1.1234567890', deviceCode: 'dev-code-1' };
  const deployGithubReq = {
    siteDir: 'F:/FusionStudio/gta4/site',
    owner: 'blessdevhq',
    repo: 'fusion-gta4-source',
    description: 'GTA IV Source',
    createRepo: true
  };
  const loadRecipeReq = { projectDir: 'F:/FusionStudio/gta4' };
  const inspectLayerReq = {
    projectDir: 'F:/FusionStudio/gta4',
    url: 'https://github.com/ThirteenAG/GTAIV.EFLC.FusionFix/releases/download/v5.1.2/GTAIV.EFLC.FusionFix.zip',
    suggestedMountPath: 'GTAIV'
  };
  const saveRecipeReq = {
    projectDir: 'F:/FusionStudio/gta4',
    sourceName: 'GTA IV Remastered Source',
    maintainer: 'Fusion Community',
    title: 'Grand Theft Auto IV: Remastered',
    version: '1.1.0',
    summary: 'Graphics overhaul',
    homepageUrl: '',
    tags: ['modpack'],
    layers: []
  };

  await api.init(initReq);
  await api.keygen(keygenReq);
  await api.inspect(inspectReq);
  await api.pack(packReq);
  await api.test(testReq);
  await api.publish(publishReq);
  await api.inspectFolder(inspectFolderReq);
  await api.quickBuild(quickBuildReq);
  await api.listProjects();
  await api.openFolder(openFolderReq);
  await api.deleteProject(deleteProjectReq);
  await api.publishProject(publishProjectReq);
  await api.githubStatus();
  await api.githubDeviceStart(deviceStartReq);
  await api.githubDevicePoll(devicePollReq);
  await api.githubLogout();
  await api.deployGithubPages(deployGithubReq);
  await api.loadProjectRecipe(loadRecipeReq);
  await api.inspectLayerSource(inspectLayerReq);
  await api.saveProjectRecipe(saveRecipeReq);

  assert.deepEqual(
    calls.map((entry) => entry.command),
    [...STUDIO_COMMANDS]
  );
  assert.deepEqual(calls[0].args, { request: initReq });
  assert.deepEqual(calls[7].args, { request: quickBuildReq });
  assert.equal(calls[8].args, undefined);
  assert.deepEqual(calls[9].args, { request: openFolderReq });
  assert.deepEqual(calls[10].args, { request: deleteProjectReq });
  assert.deepEqual(calls[11].args, { request: publishProjectReq });
  assert.equal(calls[12].args, undefined);
  assert.deepEqual(calls[13].args, { request: deviceStartReq });
  assert.deepEqual(calls[14].args, { request: devicePollReq });
  assert.equal(calls[15].args, undefined);
  assert.deepEqual(calls[16].args, { request: deployGithubReq });
  assert.deepEqual(calls[17].args, { request: loadRecipeReq });
  assert.deepEqual(calls[18].args, { request: inspectLayerReq });
  assert.deepEqual(calls[19].args, { request: saveRecipeReq });
});

test('browser runtime rejects fusion_studio_* commands with action_unavailable instead of fake results', async () => {
  await assert.rejects(
    studioApi.keygen({ out: '../tool.pem' }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_keygen' } }
  );
  await assert.rejects(
    studioApi.pack({ recipe: './fusion.recipe.json', out: './dist', signingKey: null, fetchExternal: false, externalCache: null }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_pack' } }
  );
  await assert.rejects(
    studioApi.publish({ sourceDir: './dist', out: './site', publicUrl: 'https://owner.github.io/repo/', title: null }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_publish' } }
  );
  await assert.rejects(
    studioApi.inspectFolder({ dir: './game' }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_inspect_folder' } }
  );
  await assert.rejects(
    studioApi.quickBuild({
      mode: 'portable-app',
      projectDir: './proj',
      packageId: 'app',
      title: 'App',
      version: null,
      summary: null,
      maintainer: null,
      sourceFolder: './app',
      executable: 'app.exe',
      modFolder: null,
      userFilePrompt: null,
      signingKeyPath: '../app.pem',
      publicUrl: null,
      runCleanTest: true
    }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_quick_build' } }
  );
  await assert.rejects(
    studioApi.listProjects(),
    { code: 'action_unavailable', details: { command: 'fusion_studio_list_projects' } }
  );
  await assert.rejects(
    studioApi.openFolder({ path: './dist' }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_open_folder' } }
  );
  await assert.rejects(
    studioApi.deleteProject({ projectDir: './proj' }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_delete_project' } }
  );
  await assert.rejects(
    studioApi.publishProject({
      projectDir: './proj',
      publicUrl: 'https://owner.github.io/repo/',
      signingKeyPath: '../app.pem',
      runCleanTest: true
    }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_publish_project' } }
  );
  await assert.rejects(
    studioApi.githubStatus(),
    { code: 'action_unavailable', details: { command: 'fusion_studio_github_status' } }
  );
  await assert.rejects(
    studioApi.githubDeviceStart({ openBrowser: false }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_github_device_start' } }
  );
  await assert.rejects(
    studioApi.githubDevicePoll({ deviceCode: 'dev' }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_github_device_poll' } }
  );
  await assert.rejects(
    studioApi.githubLogout(),
    { code: 'action_unavailable', details: { command: 'fusion_studio_github_logout' } }
  );
  await assert.rejects(
    studioApi.deployGithubPages({
      siteDir: './proj/site',
      owner: 'owner',
      repo: 'repo',
      createRepo: true
    }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_deploy_github_pages' } }
  );
  await assert.rejects(
    studioApi.loadProjectRecipe({ projectDir: './proj' }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_load_project_recipe' } }
  );
  await assert.rejects(
    studioApi.inspectLayerSource({ projectDir: './proj', url: 'https://example.org/mod.zip' }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_inspect_layer_source' } }
  );
  await assert.rejects(
    studioApi.saveProjectRecipe({
      projectDir: './proj',
      sourceName: 'Demo',
      maintainer: 'Author',
      title: 'Demo',
      version: '1.0.0',
      summary: '',
      homepageUrl: '',
      tags: [],
      layers: []
    }),
    { code: 'action_unavailable', details: { command: 'fusion_studio_save_project_recipe' } }
  );
});

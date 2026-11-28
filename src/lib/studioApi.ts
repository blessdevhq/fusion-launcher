import { invoke } from '@tauri-apps/api/core';
import { isTauriRuntime } from './runtime.ts';
import type {
  StudioDeleteProjectRequest,
  StudioDeployGithubPagesReport,
  StudioDeployGithubPagesRequest,
  StudioFolderScan,
  StudioGithubDevicePollReport,
  StudioGithubDevicePollRequest,
  StudioGithubDeviceStartReport,
  StudioGithubDeviceStartRequest,
  StudioGithubStatus,
  StudioInitReport,
  StudioInitRequest,
  StudioInspectFolderRequest,
  StudioInspectLayerSourceRequest,
  StudioInspectReport,
  StudioInspectRequest,
  StudioKeygenReport,
  StudioKeygenRequest,
  StudioLayerSourceInspection,
  StudioLoadProjectRecipeRequest,
  StudioOpenFolderRequest,
  StudioPackReport,
  StudioPackRequest,
  StudioProjectRecipeState,
  StudioProjectSummary,
  StudioPublishProjectReport,
  StudioPublishProjectRequest,
  StudioPublishReport,
  StudioPublishRequest,
  StudioQuickBuildReport,
  StudioQuickBuildRequest,
  StudioSaveProjectRecipeRequest,
  StudioTestReport,
  StudioTestRequest
} from '../types/fusionStudio.ts';

export interface StudioTransport {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>;
}

export const STUDIO_COMMANDS = [
  'fusion_studio_init',
  'fusion_studio_keygen',
  'fusion_studio_inspect',
  'fusion_studio_pack',
  'fusion_studio_test',
  'fusion_studio_publish',
  'fusion_studio_inspect_folder',
  'fusion_studio_quick_build',
  'fusion_studio_list_projects',
  'fusion_studio_open_folder',
  'fusion_studio_delete_project',
  'fusion_studio_publish_project',
  'fusion_studio_github_status',
  'fusion_studio_github_device_start',
  'fusion_studio_github_device_poll',
  'fusion_studio_github_logout',
  'fusion_studio_deploy_github_pages',
  'fusion_studio_load_project_recipe',
  'fusion_studio_inspect_layer_source',
  'fusion_studio_save_project_recipe'
] as const;

export type StudioCommandName = (typeof STUDIO_COMMANDS)[number];

function unavailableError(command: StudioCommandName) {
  return Object.assign(
    new Error('Fusion Studio commands require the Fusion desktop application runtime.'),
    { code: 'action_unavailable' as const, details: { command } }
  );
}

export function createStudioApi(transport?: StudioTransport) {
  async function invokeCommand<T>(command: StudioCommandName, args?: Record<string, unknown>): Promise<T> {
    if (transport) {
      return args ? transport.invoke<T>(command, args) : transport.invoke<T>(command);
    }
    if (!isTauriRuntime()) {
      throw unavailableError(command);
    }
    return args ? invoke<T>(command, args) : invoke<T>(command);
  }

  function call<T>(command: StudioCommandName, request: unknown): Promise<T> {
    return invokeCommand<T>(command, { request });
  }

  return {
    init(request: StudioInitRequest) {
      return call<StudioInitReport>('fusion_studio_init', request);
    },
    keygen(request: StudioKeygenRequest) {
      return call<StudioKeygenReport>('fusion_studio_keygen', request);
    },
    inspect(request: StudioInspectRequest) {
      return call<StudioInspectReport>('fusion_studio_inspect', request);
    },
    pack(request: StudioPackRequest) {
      return call<StudioPackReport>('fusion_studio_pack', request);
    },
    test(request: StudioTestRequest) {
      return call<StudioTestReport>('fusion_studio_test', request);
    },
    publish(request: StudioPublishRequest) {
      return call<StudioPublishReport>('fusion_studio_publish', request);
    },
    inspectFolder(request: StudioInspectFolderRequest) {
      return call<StudioFolderScan>('fusion_studio_inspect_folder', request);
    },
    quickBuild(request: StudioQuickBuildRequest) {
      return call<StudioQuickBuildReport>('fusion_studio_quick_build', request);
    },
    listProjects() {
      return invokeCommand<StudioProjectSummary[]>('fusion_studio_list_projects');
    },
    openFolder(request: StudioOpenFolderRequest) {
      return call<void>('fusion_studio_open_folder', request);
    },
    deleteProject(request: StudioDeleteProjectRequest) {
      return call<void>('fusion_studio_delete_project', request);
    },
    publishProject(request: StudioPublishProjectRequest) {
      return call<StudioPublishProjectReport>('fusion_studio_publish_project', request);
    },
    githubStatus() {
      return invokeCommand<StudioGithubStatus>('fusion_studio_github_status');
    },
    githubDeviceStart(request: StudioGithubDeviceStartRequest) {
      return call<StudioGithubDeviceStartReport>('fusion_studio_github_device_start', request);
    },
    githubDevicePoll(request: StudioGithubDevicePollRequest) {
      return call<StudioGithubDevicePollReport>('fusion_studio_github_device_poll', request);
    },
    githubLogout() {
      return invokeCommand<void>('fusion_studio_github_logout');
    },
    deployGithubPages(request: StudioDeployGithubPagesRequest) {
      return call<StudioDeployGithubPagesReport>('fusion_studio_deploy_github_pages', request);
    },
    loadProjectRecipe(request: StudioLoadProjectRecipeRequest) {
      return call<StudioProjectRecipeState>('fusion_studio_load_project_recipe', request);
    },
    inspectLayerSource(request: StudioInspectLayerSourceRequest) {
      return call<StudioLayerSourceInspection>('fusion_studio_inspect_layer_source', request);
    },
    saveProjectRecipe(request: StudioSaveProjectRecipeRequest) {
      return call<StudioProjectRecipeState>('fusion_studio_save_project_recipe', request);
    }
  };
}

export const studioApi = createStudioApi();

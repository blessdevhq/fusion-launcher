'use client';

import { ControllerHintBar } from './ControllerHintBar';
import { Sidebar } from './Sidebar';
import type { LauncherView } from '../../stores/launcherStore.ts';
import type { ReactNode } from 'react';

interface AppShellProps {
  activeView: LauncherView;
  sourcesCount: number;
  activeOperationsCount: number;
  onNavigate: (view: LauncherView) => void;
  onOpenSettings: () => void;
  onFocus: (focusId: string) => void;
  children: ReactNode;
}

export function AppShell({
  activeView,
  sourcesCount,
  activeOperationsCount,
  onNavigate,
  onOpenSettings,
  onFocus,
  children
}: AppShellProps) {
  return (
    <main className="rh-app" data-testid="app-shell">
      <div className="rh-app-grid">
        <Sidebar
          activeView={activeView}
          sourcesCount={sourcesCount}
          activeOperationsCount={activeOperationsCount}
          onNavigate={onNavigate}
          onOpenSettings={onOpenSettings}
          onFocus={onFocus}
        />
        <section className="rh-main-surface">
          {children}
          <ControllerHintBar activeView={activeView} />
        </section>
      </div>
    </main>
  );
}

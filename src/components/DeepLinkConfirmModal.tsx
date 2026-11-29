'use client';

import { useEffect, useRef, useState } from 'react';
import {
  AlertCircle,
  ArrowLeft,
  ChevronRight,
  ExternalLink,
  Package,
  ShieldAlert,
  X,
} from 'lucide-react';
import { api } from '@/lib/api';
import { useModalFocusTrap } from '@/hooks/useModalFocusTrap';
import { getUiText } from '@/lib/i18n';
import { useLauncherStore } from '@/stores/launcherStore';
import type { FusionSourcePreview } from '@/types/fusionSource';

export interface PendingDeepLinkRequest {
  id: string;
  type: 'addSource';
  url: string;
  host: string;
  onConfirmSource: () => Promise<void>;
}

interface DeepLinkConfirmModalProps {
  request: PendingDeepLinkRequest;
  onClose: () => void;
}

export function DeepLinkConfirmModal({ request, onClose }: DeepLinkConfirmModalProps) {
  const language = useLauncherStore((s) => s.settings.language);
  const t = getUiText(language).deepLinkModal;

  const [step, setStep] = useState<1 | 2>(1);
  const [cooldown, setCooldown] = useState(true);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<FusionSourcePreview | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  const activeRequestIdRef = useRef<string>(request.id);
  const connectingRef = useRef(false);
  const modalRef = useRef<HTMLElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);

  const handleClose = () => {
    if (connectingRef.current) return;
    activeRequestIdRef.current = '';
    onClose();
  };

  useModalFocusTrap({ containerRef: modalRef, onClose: handleClose, initialFocusRef: closeRef });

  useEffect(() => {
    activeRequestIdRef.current = request.id;
    setStep(1);
    setPreview(null);
    setErrorMessage(null);
    setBusy(false);
    setCooldown(true);

    const timer = setTimeout(() => {
      setCooldown(false);
    }, 1500);

    return () => {
      clearTimeout(timer);
    };
  }, [request.id]);

  useEffect(() => {
    return () => {
      activeRequestIdRef.current = '';
    };
  }, []);

  useEffect(() => {
    setCooldown(true);
    const timer = setTimeout(() => {
      setCooldown(false);
    }, 1500);

    return () => clearTimeout(timer);
  }, [step]);

  const handleInspectSourceStep1 = async () => {
    const currentId = request.id;
    if (cooldown || busy) return;
    if (!activeRequestIdRef.current || activeRequestIdRef.current !== currentId) return;
    setBusy(true);
    setErrorMessage(null);
    try {
      const summary = await api.fusionSourcePreview(request.url);
      if (!activeRequestIdRef.current || activeRequestIdRef.current !== currentId) return;
      setPreview(summary);
      setStep(2);
    } catch (err) {
      if (activeRequestIdRef.current === currentId) {
        setErrorMessage(err instanceof Error ? err.message : String(err));
      }
    } finally {
      if (activeRequestIdRef.current === currentId) {
        setBusy(false);
      }
    }
  };

  const handleConfirmSourceStep2 = async () => {
    const currentId = request.id;
    if (cooldown || busy || connectingRef.current) return;
    if (!activeRequestIdRef.current || activeRequestIdRef.current !== currentId) return;
    connectingRef.current = true;
    setBusy(true);
    setErrorMessage(null);
    try {
      await request.onConfirmSource();
      if (activeRequestIdRef.current === currentId) onClose();
    } catch (err) {
      if (activeRequestIdRef.current === currentId) {
        setErrorMessage(err instanceof Error ? err.message : String(err));
      }
    } finally {
      connectingRef.current = false;
      if (activeRequestIdRef.current === currentId) {
        setBusy(false);
      }
    }
  };

  return (
    <div className="fixed inset-0 z-[70] grid place-items-center bg-black/75 px-5 backdrop-blur-sm">
      <section ref={modalRef} role="dialog" aria-modal="true" aria-labelledby="deep-link-title" tabIndex={-1} className="w-full max-w-lg rounded-2xl border border-white/12 bg-fusion-surface/95 p-6 shadow-[0_40px_120px_rgba(0,0,0,0.7)] outline-none">
        <header className="flex items-start gap-4">
          <div className="grid h-10 w-10 shrink-0 place-items-center rounded-md bg-amber-400/15 text-amber-200">
            <ShieldAlert className="h-5 w-5" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <h2 id="deep-link-title" className="text-xl font-bold tracking-tight text-white">
                {t.connectSourceTitle}
              </h2>
              <span className="rounded-full border border-white/20 px-2 py-0.5 text-[11px] font-medium text-white/60">
                {t.stepIndicator(step, 2)}
              </span>
            </div>
            <p className="mt-1 text-sm text-white/70">
              {t.connectSourceDesc}
            </p>
          </div>
          <button
            ref={closeRef}
            onClick={handleClose}
            disabled={step === 2 && busy}
            className="grid h-9 w-9 place-items-center rounded-md border border-white/10 text-white/60 transition hover:text-white"
            title={t.cancel}
          >
            <X className="h-4 w-4" />
          </button>
        </header>

        {errorMessage && (
          <div className="mt-4 flex items-start gap-2.5 rounded-lg border border-red-500/30 bg-red-500/10 p-3 text-sm text-red-200">
            <AlertCircle className="mt-0.5 h-4 w-4 shrink-0 text-red-400" />
            <div className="min-w-0 flex-1 select-text break-words">{errorMessage}</div>
          </div>
        )}

        {step === 1 && (
          <div className="mt-5 space-y-3">
            <div className="rounded-lg border border-white/10 bg-black/40 p-3">
              <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-white/50">
                <ExternalLink className="h-3.5 w-3.5" />
                {t.targetHost}
              </div>
              <div className="mt-1 text-base font-bold text-white selection:bg-white/20">
                {request.host}
              </div>
            </div>

            <div className="rounded-lg border border-white/10 bg-black/40 p-3">
              <div className="text-xs font-semibold uppercase tracking-wider text-white/50">
                {t.fullResource}
              </div>
              <div className="mt-1 break-all font-mono text-xs text-white/80 select-all">
                {request.url}
              </div>
            </div>
          </div>
        )}

        {step === 2 && preview && (
          <div className="mt-5 space-y-3">
            <div className="rounded-lg border border-white/10 bg-black/40 p-3">
              <div className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-white/50">
                <Package className="h-3.5 w-3.5" />
                {preview.name}
              </div>
              <div className="mt-2 grid grid-cols-2 gap-3 text-xs text-white/75">
                <div>
                  <span className="text-white/45">ID:</span>{' '}
                  <span className="font-mono text-white/90">{preview.sourceId}</span>
                </div>
                <div>
                  <span className="text-white/45">Catalog:</span>{' '}
                  <span className="font-semibold text-white/90">{preview.gameCount}</span>
                </div>
              </div>
            </div>

            <div className="rounded-lg border border-white/10 bg-black/40 p-3">
              <div className="text-xs font-semibold uppercase tracking-wider text-white/50">
                {t.targetHost}
              </div>
              <div className="mt-1 font-mono text-xs text-white/80">
                {request.host}
              </div>
            </div>
          </div>
        )}

        <footer className="mt-6 flex items-center justify-between gap-3">
          {step === 2 ? (
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                setStep(1);
                setErrorMessage(null);
              }}
              className="inline-flex items-center gap-1.5 rounded-lg border border-white/15 px-3 py-2 text-sm font-medium text-white/80 transition hover:bg-white/5 hover:text-white"
            >
              <ArrowLeft className="h-4 w-4" />
              {t.back}
            </button>
          ) : (
            <button
              type="button"
              onClick={handleClose}
              className="rounded-lg border border-white/15 px-4 py-2 text-sm font-medium text-white/80 transition hover:bg-white/5 hover:text-white"
            >
              {t.cancel}
            </button>
          )}

          <div className="flex items-center gap-3">
            {step === 2 && (
              <button
                type="button"
                onClick={handleClose}
                disabled={busy}
                className="rounded-lg border border-white/15 px-4 py-2 text-sm font-medium text-white/80 transition hover:bg-white/5 hover:text-white"
              >
                {t.cancel}
              </button>
            )}

            {step === 1 ? (
              <button
                type="button"
                data-testid="deep-link-inspect"
                disabled={cooldown || busy}
                onClick={handleInspectSourceStep1}
                className={`inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-sm font-semibold transition ${
                  cooldown || busy
                    ? 'cursor-not-allowed bg-fusion-primary/40 text-white/50'
                    : 'bg-fusion-primary text-white shadow-lg shadow-fusion-primary/30 hover:bg-fusion-primary/90'
                }`}
              >
                {busy ? t.fetching : cooldown ? t.inspectCooldown : t.inspectManifest}
                <ChevronRight className="h-4 w-4" />
              </button>
            ) : (
              <button
                type="button"
                data-testid="deep-link-connect"
                disabled={cooldown || busy}
                onClick={handleConfirmSourceStep2}
                className={`rounded-lg px-4 py-2 text-sm font-semibold transition ${
                  cooldown || busy
                    ? 'cursor-not-allowed bg-fusion-primary/40 text-white/50'
                    : 'bg-fusion-primary text-white shadow-lg shadow-fusion-primary/30 hover:bg-fusion-primary/90'
                }`}
              >
                {busy ? t.processing : cooldown ? t.confirmCooldown : t.confirmProceed}
              </button>
            )}
          </div>
        </footer>
      </section>
    </div>
  );
}

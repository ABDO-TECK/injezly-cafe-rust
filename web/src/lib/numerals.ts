import { useEffect } from 'react';

export type NumeralSystem = 'western' | 'arabic_indic';

const WESTERN_TO_ARABIC: Record<string, string> = {
  '0': '٠',
  '1': '١',
  '2': '٢',
  '3': '٣',
  '4': '٤',
  '5': '٥',
  '6': '٦',
  '7': '٧',
  '8': '٨',
  '9': '٩',
};

const ARABIC_TO_WESTERN: Record<string, string> = {
  '٠': '0',
  '١': '1',
  '٢': '2',
  '٣': '3',
  '٤': '4',
  '٥': '5',
  '٦': '6',
  '٧': '7',
  '٨': '8',
  '٩': '9',
};

export function toArabicIndicDigits(input: string): string {
  return input.replace(/[0-9]/g, (d) => WESTERN_TO_ARABIC[d] ?? d);
}

export function toWesternDigits(input: string): string {
  return input.replace(/[٠-٩]/g, (d) => ARABIC_TO_WESTERN[d] ?? d);
}

export function formatDigits(value: string | number, system: NumeralSystem): string {
  const s = String(value);
  return system === 'arabic_indic' ? toArabicIndicDigits(s) : toWesternDigits(s);
}

const SKIP_TAGS = new Set([
  'INPUT',
  'TEXTAREA',
  'SELECT',
  'OPTION',
  'SCRIPT',
  'STYLE',
  'SVG',
  'PATH',
  'CODE',
  'PRE',
]);

function shouldSkipText(text: string): boolean {
  const t = text.trim();
  if (!t) return true;
  if (
    t.includes('http://') ||
    t.includes('https://') ||
    t.includes('@') ||
    t.startsWith('MC-') ||
    t.startsWith('INJ2-') ||
    t.startsWith('CLK2-') ||
    t.startsWith('sha256:') ||
    /^v?\d+\.\d+\.\d+/.test(t)
  ) {
    return true;
  }
  return false;
}

function shouldSkipElement(el: Element | null): boolean {
  let cur: Element | null = el;
  while (cur) {
    if (SKIP_TAGS.has(cur.tagName)) return true;
    if (cur.getAttribute('data-latin-digits') === 'true') return true;
    if (cur instanceof HTMLElement && cur.isContentEditable) return true;
    cur = cur.parentElement;
  }
  return false;
}

function convertTextNode(node: Text, system: NumeralSystem) {
  const val = node.nodeValue;
  if (!val) return;
  const hasTargetDigit =
    system === 'arabic_indic' ? /[0-9]/.test(val) : /[٠-٩]/.test(val);
  if (!hasTargetDigit || shouldSkipText(val)) return;
  if (shouldSkipElement(node.parentElement)) return;
  const next = system === 'arabic_indic' ? toArabicIndicDigits(val) : toWesternDigits(val);
  if (next !== val) {
    node.nodeValue = next;
  }
}

function walkAndConvert(root: Node, system: NumeralSystem) {
  if (root.nodeType === Node.TEXT_NODE) {
    convertTextNode(root as Text, system);
    return;
  }
  if (root.nodeType !== Node.ELEMENT_NODE) return;
  const el = root as Element;
  if (shouldSkipElement(el)) return;
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  let cur = walker.nextNode();
  while (cur) {
    convertTextNode(cur as Text, system);
    cur = walker.nextNode();
  }
}

export function useGlobalNumeralObserver(system: NumeralSystem) {
  useEffect(() => {
    const root = document.getElementById('root') ?? document.body;
    if (!root) return;
    document.documentElement.dataset.numeralSystem = system;
    walkAndConvert(root, system);

    let rafId: number | null = null;
    const dirtyNodes = new Set<Node>();
    const observer = new MutationObserver((records) => {
      for (const record of records) {
        if (record.type === 'characterData') {
          dirtyNodes.add(record.target);
        } else if (record.type === 'childList') {
          record.addedNodes.forEach((node) => {
            dirtyNodes.add(node);
          });
        }
      }
      if (dirtyNodes.size === 0 || rafId !== null) return;
      rafId = window.requestAnimationFrame(() => {
        rafId = null;
        const batch = Array.from(dirtyNodes);
        dirtyNodes.clear();
        for (const node of batch) {
          if (node.isConnected) {
            walkAndConvert(node, system);
          }
        }
      });
    });

    observer.observe(root, {
      childList: true,
      subtree: true,
      characterData: true,
    });

    return () => {
      observer.disconnect();
      dirtyNodes.clear();
      if (rafId !== null) {
        window.cancelAnimationFrame(rafId);
        rafId = null;
      }
    };
  }, [system]);
}

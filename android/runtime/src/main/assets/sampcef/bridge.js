(function () {
  'use strict';

  if (window.__sampcefInstalled) {
    return;
  }

  const native = window.__sampcefNative;

  if (!native) {
    return;
  }

  Object.defineProperty(window, '__sampcefInstalled', { value: true });

  try {
    delete window.__sampcefNative;
  } catch (error) {
  }

  const isTop = window === window.top;
  const MESSAGE_KEY = '__sampcef';
  const subscriptions = new Map();

  let state = {};

  try {
    state = JSON.parse(native.state()) || {};
  } catch (error) {
    state = {};
  }

  function encode(value) {
    if (typeof value === 'boolean' || typeof value === 'string') {
      return value;
    }

    if (typeof value === 'number') {
      if (Number.isInteger(value) && value >= -2147483648 && value <= 2147483647 && !Object.is(value, -0)) {
        return { i: value };
      }

      return { d: Number.isFinite(value) ? value : String(value) };
    }

    if (Array.isArray(value)) {
      return value.map(encode);
    }

    return null;
  }

  function encodeArgs(args) {
    return JSON.stringify(Array.prototype.map.call(args, encode));
  }

  function decode(value) {
    if (value === null || value === undefined) {
      return undefined;
    }

    if (Array.isArray(value)) {
      return value.map(decode);
    }

    if (typeof value === 'object') {
      return typeof value.__f === 'string' ? Number(value.__f) : undefined;
    }

    return value;
  }

  function childFrames() {
    const frames = [];

    for (let index = 0; index < window.frames.length; index++) {
      try {
        frames.push(window.frames[index]);
      } catch (error) {
      }
    }

    return frames;
  }

  function relay(type, payload, target) {
    const message = { [MESSAGE_KEY]: 1, t: type, p: payload };
    const targets = target ? [target] : childFrames();

    for (const frame of targets) {
      try {
        frame.postMessage(message, '*');
      } catch (error) {
      }
    }
  }

  function dispatch(name, args) {
    const list = subscriptions.get(name);

    if (list) {
      for (const callback of list.slice()) {
        if (typeof callback !== 'function') {
          continue;
        }

        try {
          callback.apply(window, args);
        } catch (error) {
          console.error(error);
        }
      }
    }
  }

  const cef = {
    version: '0.1.0',

    set_focus() {
      if (arguments.length !== 1) {
        return;
      }

      native.setFocus(encodeArgs(arguments));
    },

    hide() {
      if (arguments.length !== 1) {
        return;
      }

      native.hide(encodeArgs(arguments));
    },

    on(name, callback) {
      if (arguments.length !== 2) {
        return;
      }

      const key = typeof name === 'string' ? name : '';

      if (!subscriptions.has(key)) {
        subscriptions.set(key, []);
      }

      subscriptions.get(key).push(callback);
    },

    off(name, callback) {
      if (arguments.length !== 2) {
        return;
      }

      const key = typeof name === 'string' ? name : '';
      const list = subscriptions.get(key);

      if (!list) {
        return;
      }

      const index = list.indexOf(callback);

      if (index !== -1) {
        list.splice(index, 1);
      }
    },

    emit() {
      if (arguments.length === 0) {
        return false;
      }

      native.emit(encodeArgs(arguments));
    }
  };

  window.cef = cef;

  const viewport = {
    element: null,

    content() {
      const width = Math.max(1, Math.round(state.viewportWidth || 0));
      const ratio = window.devicePixelRatio || 1;

      if (state.pixelPerfect && state.viewportWidth > 1) {
        const scale = 1 / ratio;
        return 'width=' + width + ', initial-scale=' + scale + ', minimum-scale=' + scale + ', maximum-scale=' + scale + ', user-scalable=no';
      }

      return 'width=device-width, initial-scale=1, minimum-scale=1, maximum-scale=1, user-scalable=no';
    },

    apply() {
      if (!isTop) {
        return;
      }

      const head = document.head || document.documentElement;

      if (!head) {
        return;
      }

      if (!this.element) {
        this.element = document.createElement('meta');
        this.element.name = 'viewport';
        this.element.setAttribute('data-sampcef', '1');
        head.insertBefore(this.element, head.firstChild);
      }

      this.element.content = this.content();
    },

    install() {
      if (!isTop) {
        return;
      }

      if (document.head) {
        this.apply();
        return;
      }

      const observer = new MutationObserver(() => {
        if (document.head) {
          observer.disconnect();
          this.apply();
        }
      });

      observer.observe(document, { childList: true, subtree: true });
      document.addEventListener('DOMContentLoaded', () => {
        observer.disconnect();
        this.apply();
      }, { once: true });
    }
  };

  const audio = {
    contexts: new Set(),
    elements: new Set(),
    virtualVolume: new WeakMap(),
    routed: new WeakSet(),
    bridgeContext: null,
    volumeDescriptor: Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, 'volume'),

    masterGain() {
      if (state.paused || (state.muted && !state.external)) {
        return 0;
      }

      const gain = Number(state.gain);
      return Number.isFinite(gain) ? Math.max(0, gain) : 1;
    },

    fallbackGain() {
      const master = this.masterGain();

      if (!state.external) {
        return master;
      }

      const spatial = state.spatial;

      if (!spatial || !Array.isArray(spatial.o)) {
        return 0;
      }

      let best = 0;

      for (const object of spatial.o) {
        if (object[4]) {
          best = Math.max(best, Number(object[5]) || 0);
        }
      }

      return master * Math.min(1, best);
    },

    toWebAudio(x, y, z) {
      return [x, z, -y];
    },

    setParam(param, value, context) {
      if (!param) {
        return;
      }

      try {
        param.setTargetAtTime(value, context.currentTime, 0.015);
      } catch (error) {
        param.value = value;
      }
    },

    setupContext(context) {
      if (context.__sampcef) {
        return context.__sampcef;
      }

      const realDestination = audio.destinationDescriptor.get.call(context);
      const input = context.createGain();
      const master = context.createGain();

      master.connect(realDestination);

      for (const key of ['maxChannelCount']) {
        try {
          Object.defineProperty(input, key, { get: () => realDestination[key] });
        } catch (error) {
        }
      }

      const entry = {
        context,
        input,
        master,
        realDestination,
        direct: false,
        objects: new Map()
      };

      Object.defineProperty(context, '__sampcef', { value: entry });
      this.contexts.add(entry);
      this.applyContext(entry);

      return entry;
    },

    applyContext(entry) {
      const context = entry.context;

      if (context.state === 'closed') {
        this.contexts.delete(entry);
        return;
      }

      this.setParam(entry.master.gain, this.masterGain(), context);

      if (!state.external) {
        if (!entry.direct) {
          for (const object of entry.objects.values()) {
            try {
              entry.input.disconnect(object.panner);
            } catch (error) {
            }
          }

          entry.objects.clear();
          entry.input.connect(entry.master);
          entry.direct = true;
        }

        return;
      }

      if (entry.direct) {
        try {
          entry.input.disconnect(entry.master);
        } catch (error) {
        }

        entry.direct = false;
      }

      const spatial = state.spatial;
      const seen = new Set();

      if (spatial && Array.isArray(spatial.l)) {
        const listener = context.listener;
        const position = this.toWebAudio(spatial.l[0], spatial.l[1], spatial.l[2]);
        const front = this.toWebAudio(spatial.l[3], spatial.l[4], spatial.l[5]);
        const up = this.toWebAudio(spatial.l[6], spatial.l[7], spatial.l[8]);

        if (listener.positionX) {
          this.setParam(listener.positionX, position[0], context);
          this.setParam(listener.positionY, position[1], context);
          this.setParam(listener.positionZ, position[2], context);
          this.setParam(listener.forwardX, front[0], context);
          this.setParam(listener.forwardY, front[1], context);
          this.setParam(listener.forwardZ, front[2], context);
          this.setParam(listener.upX, up[0], context);
          this.setParam(listener.upY, up[1], context);
          this.setParam(listener.upZ, up[2], context);
        } else {
          listener.setPosition(position[0], position[1], position[2]);
          listener.setOrientation(front[0], front[1], front[2], up[0], up[1], up[2]);
        }

        for (const object of spatial.o || []) {
          const id = object[0];
          seen.add(id);

          let node = entry.objects.get(id);

          if (!node) {
            const panner = context.createPanner();
            const gain = context.createGain();

            panner.panningModel = 'HRTF';
            panner.distanceModel = 'linear';
            panner.rolloffFactor = 1;
            panner.connect(gain);
            gain.connect(entry.master);
            entry.input.connect(panner);

            node = { panner, gain };
            entry.objects.set(id, node);
          }

          node.panner.refDistance = Number(spatial.r) || 0;
          node.panner.maxDistance = Math.max(node.panner.refDistance + 0.0001, Number(spatial.m) || 0.0001);

          const source = this.toWebAudio(object[1], object[2], object[3]);

          if (node.panner.positionX) {
            this.setParam(node.panner.positionX, source[0], context);
            this.setParam(node.panner.positionY, source[1], context);
            this.setParam(node.panner.positionZ, source[2], context);
          } else {
            node.panner.setPosition(source[0], source[1], source[2]);
          }

          this.setParam(node.gain.gain, object[4] ? 1 : 0, context);
        }
      }

      for (const [id, node] of entry.objects) {
        if (!seen.has(id)) {
          try {
            entry.input.disconnect(node.panner);
            node.gain.disconnect();
          } catch (error) {
          }

          entry.objects.delete(id);
        }
      }
    },

    canRoute(element) {
      const source = element.currentSrc || element.src || '';

      if (!source) {
        return false;
      }

      if (source.startsWith('blob:') || source.startsWith('data:')) {
        return true;
      }

      try {
        const url = new URL(source, location.href);

        if (url.origin === location.origin) {
          return true;
        }
      } catch (error) {
        return false;
      }

      return element.crossOrigin !== null && element.crossOrigin !== undefined;
    },

    route(element) {
      if (!state.external || this.routed.has(element) || !this.canRoute(element)) {
        return;
      }

      try {
        if (!this.bridgeContext) {
          const Context = window.AudioContext || window.webkitAudioContext;
          this.bridgeContext = new Context();
        }

        const source = this.bridgeContext.createMediaElementSource(element);
        source.connect(this.bridgeContext.destination);
        this.routed.add(element);

        if (this.bridgeContext.state === 'suspended') {
          this.bridgeContext.resume().catch(() => {});
        }
      } catch (error) {
      }
    },

    applyElement(element) {
      const virtual = this.virtualVolume.has(element) ? this.virtualVolume.get(element) : 1;
      const factor = this.routed.has(element) ? 1 : this.fallbackGain();

      try {
        this.volumeDescriptor.set.call(element, Math.max(0, Math.min(1, virtual * factor)));
      } catch (error) {
      }
    },

    track(element) {
      if (!(element instanceof HTMLMediaElement)) {
        return;
      }

      if (!this.virtualVolume.has(element)) {
        try {
          this.virtualVolume.set(element, this.volumeDescriptor.get.call(element));
        } catch (error) {
          this.virtualVolume.set(element, 1);
        }
      }

      if (!this.elements.has(element)) {
        this.elements.add(element);
      }

      this.route(element);
      this.applyElement(element);
    },

    apply() {
      for (const entry of Array.from(this.contexts)) {
        this.applyContext(entry);
      }

      for (const element of Array.from(this.elements)) {
        if (!element.isConnected && element.paused) {
          this.elements.delete(element);
          continue;
        }

        this.applyElement(element);
      }
    },

    install() {
      const self = this;
      const descriptor = this.volumeDescriptor;

      if (descriptor && descriptor.set) {
        Object.defineProperty(HTMLMediaElement.prototype, 'volume', {
          configurable: true,
          enumerable: descriptor.enumerable,
          get() {
            return self.virtualVolume.has(this) ? self.virtualVolume.get(this) : descriptor.get.call(this);
          },
          set(value) {
            const number = Number(value);

            if (!Number.isFinite(number) || number < 0 || number > 1) {
              descriptor.set.call(this, value);
              return;
            }

            self.virtualVolume.set(this, number);
            self.track(this);
          }
        });
      }

      const play = HTMLMediaElement.prototype.play;

      HTMLMediaElement.prototype.play = function () {
        self.track(this);
        return play.apply(this, arguments);
      };

      for (const type of ['play', 'playing', 'loadedmetadata', 'volumechange']) {
        document.addEventListener(type, (event) => {
          if (event.target instanceof HTMLMediaElement) {
            self.track(event.target);
          }
        }, true);
      }

      const Base = window.BaseAudioContext || window.AudioContext;

      if (Base) {
        const destination = Object.getOwnPropertyDescriptor(Base.prototype, 'destination');

        if (destination && destination.get) {
          this.destinationDescriptor = destination;

          Object.defineProperty(Base.prototype, 'destination', {
            configurable: true,
            enumerable: destination.enumerable,
            get() {
              if (window.OfflineAudioContext && this instanceof window.OfflineAudioContext) {
                return destination.get.call(this);
              }

              return self.setupContext(this).input;
            }
          });
        }
      }
    }
  };

  function applyState(next) {
    if (!next || typeof next !== 'object') {
      return;
    }

    const viewportChanged = next.viewportWidth !== state.viewportWidth || next.pixelPerfect !== state.pixelPerfect;

    state = Object.assign({}, state, next);

    if (viewportChanged) {
      viewport.apply();
    }

    audio.apply();
    relay('state', next);
  }

  const keyCodeDescriptor = {
    keyCode: true,
    which: true,
    charCode: true
  };

  function dispatchKey(payload) {
    const target = document.activeElement || document.body || document.documentElement || document;
    const init = {
      key: payload.key,
      code: payload.code,
      location: payload.location || 0,
      repeat: !!payload.repeat,
      shiftKey: !!payload.shift,
      ctrlKey: !!payload.ctrl,
      altKey: !!payload.alt,
      metaKey: !!payload.meta,
      bubbles: true,
      cancelable: true,
      composed: true,
      view: window
    };

    const event = new KeyboardEvent(payload.type, init);
    const legacy = {
      keyCode: payload.keyCode || 0,
      which: payload.keyCode || 0,
      charCode: payload.type === 'keypress' ? (payload.charCode || 0) : 0
    };

    for (const name of Object.keys(keyCodeDescriptor)) {
      try {
        Object.defineProperty(event, name, { get: () => legacy[name] });
      } catch (error) {
      }
    }

    target.dispatchEvent(event);
  }

  window.addEventListener('message', (event) => {
    const data = event.data;

    if (!data || typeof data !== 'object' || data[MESSAGE_KEY] !== 1) {
      return;
    }

    if (data.t === 'hello') {
      if (childFrames().indexOf(event.source) !== -1) {
        relay('state', state, event.source);
      }

      return;
    }

    if (event.source !== window.parent || isTop) {
      return;
    }

    if (data.t === 'state') {
      applyState(data.p);
    } else if (data.t === 'event' && data.p) {
      dispatch(data.p.name, data.p.args || []);
      relay('event', data.p);
    }
  });

  Object.defineProperty(window, '__sampcefDispatch', {
    value(name, json) {
      let args = [];

      try {
        args = (JSON.parse(json) || []).map(decode);
      } catch (error) {
        args = [];
      }

      dispatch(name, args);
      relay('event', { name, args });
    }
  });

  Object.defineProperty(window, '__sampcefState', {
    value(next) {
      applyState(next);
    }
  });

  Object.defineProperty(window, '__sampcefKey', {
    value(payload) {
      dispatchKey(payload);
    }
  });

  audio.install();
  viewport.install();

  if (!isTop) {
    try {
      window.parent.postMessage({ [MESSAGE_KEY]: 1, t: 'hello' }, '*');
    } catch (error) {
    }
  }

  const style = () => {
    const root = document.documentElement;

    if (root && !root.style.getPropertyValue('-webkit-text-size-adjust')) {
      root.style.setProperty('-webkit-text-size-adjust', '100%');
      root.style.setProperty('text-size-adjust', '100%');
    }
  };

  if (document.documentElement) {
    style();
  } else {
    document.addEventListener('DOMContentLoaded', style, { once: true });
  }
})();

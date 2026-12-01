import { describe, expect, it } from 'vitest';
import { isEngineAddress, normaliseEngineAddress } from './engineAddress';

describe('normaliseEngineAddress', () => {
  it('trims what was pasted and drops trailing slashes', () => {
    expect(normaliseEngineAddress('  http://192.168.1.5:18087  ')).toBe('http://192.168.1.5:18087');
    expect(normaliseEngineAddress('http://192.168.1.5:18087/')).toBe('http://192.168.1.5:18087');
    expect(normaliseEngineAddress('https://gpu.example.com//')).toBe('https://gpu.example.com');
    expect(normaliseEngineAddress('')).toBe('');
  });
});

describe('isEngineAddress', () => {
  it('accepts an http or https address with a host', () => {
    expect(isEngineAddress('http://127.0.0.1:18087')).toBe(true);
    expect(isEngineAddress('http://192.168.1.5:18087')).toBe(true);
    expect(isEngineAddress('https://abc--8791.ap-shanghai2.cloudstudio.club')).toBe(true);
    expect(isEngineAddress('http://gpu-box.local:18087/')).toBe(true);
    expect(isEngineAddress('HTTP://UPPER.EXAMPLE:18087')).toBe(true);
  });

  it('refuses what the service would refuse rather than sending it', () => {
    expect(isEngineAddress('')).toBe(false);
    expect(isEngineAddress('192.168.1.5:18087')).toBe(false);
    expect(isEngineAddress('http://')).toBe(false);
    expect(isEngineAddress('ftp://192.168.1.5:18087')).toBe(false);
    expect(isEngineAddress('just a name')).toBe(false);
  });
});

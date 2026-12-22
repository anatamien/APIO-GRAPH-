import {afterEach,expect,test,vi} from 'vitest';
import {saveImage} from '../../src/platform/files';

const invoke=vi.hoisted(()=>vi.fn().mockResolvedValue('saved.svg'));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
afterEach(()=>{vi.unstubAllGlobals();invoke.mockClear()});

test('desktop export sends a safe encoded dialog name without changing its image bytes',async()=>{
 vi.stubGlobal('window',{__TAURI_INTERNALS__:{}});
 const bytes=new Uint8Array([1,2,3]);
 const title='\u041e\u043f\u044b\u0442 / A';
 await expect(saveImage(bytes,'svg',undefined,title)).resolves.toBe('saved.svg');
 expect(invoke).toHaveBeenCalledWith('save_image',bytes,{headers:{
  'x-apio-extension':'svg','x-apio-image-name':encodeURIComponent(title.replace('/','_'))
 }});
});

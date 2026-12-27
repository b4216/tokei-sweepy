//! Minimal self-contained IL2CPP reflection & runtime helper resolved from `GameAssembly.dll`.

#![allow(dead_code)]

use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;
use std::sync::OnceLock;

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

pub type Object = *mut c_void;
pub type Class = *mut c_void;
pub type Method = *mut c_void;
pub type Field = *mut c_void;
pub type Image = *mut c_void;
pub type Assembly = *mut c_void;
pub type Domain = *mut c_void;
pub type Type = *mut c_void;

type DomainGetFn = unsafe extern "C" fn() -> Domain;
type DomainGetAssembliesFn = unsafe extern "C" fn(Domain, *mut usize) -> *mut Assembly;
type AssemblyGetImageFn = unsafe extern "C" fn(Assembly) -> Image;
type ClassFromNameFn = unsafe extern "C" fn(Image, *const c_char, *const c_char) -> Class;
type ClassGetMethodFn = unsafe extern "C" fn(Class, *const c_char, i32) -> Method;
type ClassGetFieldFn = unsafe extern "C" fn(Class, *const c_char) -> Field;
type FieldGetOffsetFn = unsafe extern "C" fn(Field) -> usize;
type ClassGetParentFn = unsafe extern "C" fn(Class) -> Class;
type ClassGetNameFn = unsafe extern "C" fn(Class) -> *const c_char;
type ClassGetTypeFn = unsafe extern "C" fn(Class) -> Type;
type TypeGetObjectFn = unsafe extern "C" fn(Type) -> Object;
type ObjectGetClassFn = unsafe extern "C" fn(Object) -> Class;
type ObjectUnboxFn = unsafe extern "C" fn(Object) -> *mut c_void;
type ArrayLengthFn = unsafe extern "C" fn(Object) -> u32;
type StringCharsFn = unsafe extern "C" fn(Object) -> *const u16;
type StringLengthFn = unsafe extern "C" fn(Object) -> i32;
type RuntimeInvokeFn = unsafe extern "C" fn(Method, Object, *mut *mut c_void, *mut Object) -> Object;

struct Api {
    domain_get: DomainGetFn,
    domain_get_assemblies: DomainGetAssembliesFn,
    assembly_get_image: AssemblyGetImageFn,
    class_from_name: ClassFromNameFn,
    class_get_method: ClassGetMethodFn,
    class_get_field: ClassGetFieldFn,
    field_get_offset: FieldGetOffsetFn,
    class_get_parent: ClassGetParentFn,
    class_get_name: ClassGetNameFn,
    class_get_type: ClassGetTypeFn,
    type_get_object: TypeGetObjectFn,
    object_get_class: ObjectGetClassFn,
    object_unbox: ObjectUnboxFn,
    array_length: ArrayLengthFn,
    string_chars: StringCharsFn,
    string_length: StringLengthFn,
    runtime_invoke: RuntimeInvokeFn,
}

static API: OnceLock<Api> = OnceLock::new();

unsafe fn sym<T: Copy>(h: *mut c_void, name: &[u8]) -> Option<T> {
    let p = GetProcAddress(h, name.as_ptr())?;
    Some(std::mem::transmute_copy(&p))
}

fn api() -> Option<&'static Api> {
    if let Some(a) = API.get() {
        return Some(a);
    }
    let wide: Vec<u16> = "GameAssembly.dll\0".encode_utf16().collect();
    let a = unsafe {
        let h = GetModuleHandleW(wide.as_ptr());
        if h.is_null() {
            return None;
        }
        Api {
            domain_get: sym(h, b"il2cpp_domain_get\0")?,
            domain_get_assemblies: sym(h, b"il2cpp_domain_get_assemblies\0")?,
            assembly_get_image: sym(h, b"il2cpp_assembly_get_image\0")?,
            class_from_name: sym(h, b"il2cpp_class_from_name\0")?,
            class_get_method: sym(h, b"il2cpp_class_get_method_from_name\0")?,
            class_get_field: sym(h, b"il2cpp_class_get_field_from_name\0")?,
            field_get_offset: sym(h, b"il2cpp_field_get_offset\0")?,
            class_get_parent: sym(h, b"il2cpp_class_get_parent\0")?,
            class_get_name: sym(h, b"il2cpp_class_get_name\0")?,
            class_get_type: sym(h, b"il2cpp_class_get_type\0")?,
            type_get_object: sym(h, b"il2cpp_type_get_object\0")?,
            object_get_class: sym(h, b"il2cpp_object_get_class\0")?,
            object_unbox: sym(h, b"il2cpp_object_unbox\0")?,
            array_length: sym(h, b"il2cpp_array_length\0")?,
            string_chars: sym(h, b"il2cpp_string_chars\0")?,
            string_length: sym(h, b"il2cpp_string_length\0")?,
            runtime_invoke: sym(h, b"il2cpp_runtime_invoke\0")?,
        }
    };
    let _ = API.set(a);
    API.get()
}

pub fn ready() -> bool {
    let Some(a) = api() else {
        return false;
    };
    unsafe { !(a.domain_get)().is_null() }
}

pub fn class(full_name: &str) -> Class {
    let Some(a) = api() else {
        return ptr::null_mut();
    };
    let (ns, name) = match full_name.rsplit_once('.') {
        Some((n, c)) => (n, c),
        None => ("", full_name),
    };
    let Ok(ns_c) = CString::new(ns) else {
        return ptr::null_mut();
    };
    let Ok(name_c) = CString::new(name) else {
        return ptr::null_mut();
    };
    unsafe {
        let dom = (a.domain_get)();
        if dom.is_null() {
            return ptr::null_mut();
        }
        let mut count = 0usize;
        let asms = (a.domain_get_assemblies)(dom, &mut count);
        if asms.is_null() {
            return ptr::null_mut();
        }
        for i in 0..count {
            let asm = *asms.add(i);
            if asm.is_null() {
                continue;
            }
            let img = (a.assembly_get_image)(asm);
            if img.is_null() {
                continue;
            }
            let k = (a.class_from_name)(img, ns_c.as_ptr(), name_c.as_ptr());
            if !k.is_null() {
                return k;
            }
        }
    }
    ptr::null_mut()
}

pub fn method(klass: Class, name: &str, args: i32) -> Method {
    if klass.is_null() {
        return ptr::null_mut();
    }
    let Some(a) = api() else {
        return ptr::null_mut();
    };
    let Ok(name_c) = CString::new(name) else {
        return ptr::null_mut();
    };
    unsafe {
        let mut cur = klass;
        while !cur.is_null() {
            let m = (a.class_get_method)(cur, name_c.as_ptr(), args);
            if !m.is_null() {
                return m;
            }
            cur = (a.class_get_parent)(cur);
        }
    }
    ptr::null_mut()
}

pub fn field_offset(klass: Class, name: &str) -> Option<usize> {
    if klass.is_null() {
        return None;
    }
    let a = api()?;
    let name_c = CString::new(name).ok()?;
    unsafe {
        let mut cur = klass;
        while !cur.is_null() {
            let f = (a.class_get_field)(cur, name_c.as_ptr());
            if !f.is_null() {
                return Some((a.field_get_offset)(f));
            }
            cur = (a.class_get_parent)(cur);
        }
    }
    None
}

pub fn class_parent(klass: Class) -> Class {
    if klass.is_null() {
        return ptr::null_mut();
    }
    let Some(a) = api() else {
        return ptr::null_mut();
    };
    unsafe { (a.class_get_parent)(klass) }
}

pub fn object_class(obj: Object) -> Class {
    if obj.is_null() {
        return ptr::null_mut();
    }
    let Some(a) = api() else {
        return ptr::null_mut();
    };
    unsafe { (a.object_get_class)(obj) }
}

pub fn object_class_name(obj: Object) -> String {
    let klass = object_class(obj);
    if klass.is_null() {
        return String::new();
    }
    let Some(a) = api() else {
        return String::new();
    };
    unsafe {
        let p = (a.class_get_name)(klass);
        if p.is_null() {
            String::new()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

pub fn type_object(klass: Class) -> Object {
    if klass.is_null() {
        return ptr::null_mut();
    }
    let Some(a) = api() else {
        return ptr::null_mut();
    };
    unsafe {
        let t = (a.class_get_type)(klass);
        if t.is_null() {
            ptr::null_mut()
        } else {
            (a.type_get_object)(t)
        }
    }
}

pub fn array_len(arr: Object) -> usize {
    if arr.is_null() {
        return 0;
    }
    let Some(a) = api() else {
        return 0;
    };
    unsafe { (a.array_length)(arr) as usize }
}

pub fn runtime_invoke_exc(
    method: Method,
    obj: Object,
    params: &mut [*mut c_void],
) -> (Object, Object) {
    if method.is_null() {
        return (ptr::null_mut(), ptr::null_mut());
    }
    let Some(a) = api() else {
        return (ptr::null_mut(), ptr::null_mut());
    };
    let mut exc: Object = ptr::null_mut();
    let p = if params.is_empty() {
        ptr::null_mut()
    } else {
        params.as_mut_ptr()
    };
    let ret = unsafe { (a.runtime_invoke)(method, obj, p, &mut exc) };
    (ret, exc)
}

pub fn invoke0(obj: Object, klass: Class, name: &str) -> Object {
    if obj.is_null() || klass.is_null() {
        return ptr::null_mut();
    }
    let m = method(klass, name, 0);
    if m.is_null() {
        return ptr::null_mut();
    }
    let (ret, exc) = runtime_invoke_exc(m, obj, &mut []);
    if !exc.is_null() { ptr::null_mut() } else { ret }
}

pub fn plain_string(obj: Object) -> String {
    if obj.is_null() {
        return String::new();
    }
    let Some(a) = api() else {
        return String::new();
    };
    unsafe {
        let len = (a.string_length)(obj);
        if len <= 0 || len > 16384 {
            return String::new();
        }
        let chars = (a.string_chars)(obj);
        if chars.is_null() {
            return String::new();
        }
        let slice = std::slice::from_raw_parts(chars, len as usize);
        String::from_utf16_lossy(slice)
    }
}

pub fn unbox_i64(obj: Object) -> Option<i64> {
    if obj.is_null() {
        return None;
    }
    let a = api()?;
    unsafe {
        let p = (a.object_unbox)(obj);
        if p.is_null() {
            None
        } else {
            Some(*(p as *const i64))
        }
    }
}

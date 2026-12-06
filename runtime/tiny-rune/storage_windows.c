#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <stdint.h>

enum { PATH_CAPACITY = 1030 };

static void file_path(char *output, const char *directory, const char *name) {
    // The profile bounds the relative ASCII path at 1024 bytes plus sidecar suffixes.
    while (*directory)
        *output++ = *directory++;
    *output++ = '/';
    while ((*output++ = *name++))
        ;
}

static int missing_file(DWORD error) {
    return error == ERROR_FILE_NOT_FOUND || error == ERROR_PATH_NOT_FOUND;
}

static HANDLE open_file(const char *path, DWORD access, DWORD sharing, DWORD disposition) {
    HANDLE file = CreateFileA(path, access, sharing, NULL, disposition,
                              FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return file;
    BY_HANDLE_FILE_INFORMATION info;
    if (GetFileType(file) == FILE_TYPE_DISK && GetFileInformationByHandle(file, &info) &&
        !(info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY)))
        return file;
    CloseHandle(file);
    SetLastError(ERROR_ACCESS_DENIED);
    return INVALID_HANDLE_VALUE;
}

intptr_t tiny_store_lock(const char *directory, const char *name, intptr_t *lock) {
    char path[PATH_CAPACITY];
    file_path(path, directory, name);
    HANDLE file = open_file(path, GENERIC_READ | GENERIC_WRITE,
                            FILE_SHARE_READ | FILE_SHARE_WRITE, OPEN_ALWAYS);
    if (file == INVALID_HANDLE_VALUE)
        return -1;
    OVERLAPPED offset = {0};
    if (!LockFileEx(file, LOCKFILE_EXCLUSIVE_LOCK, 0, MAXDWORD, MAXDWORD, &offset)) {
        CloseHandle(file);
        return -1;
    }
    *lock = (intptr_t)file;
    return (intptr_t)directory;
}

void tiny_store_close(intptr_t directory, intptr_t lock) {
    (void)directory;
    CloseHandle((HANDLE)lock);
}

intptr_t tiny_store_read(intptr_t directory, const char *name, char *output, size_t capacity) {
    char path[PATH_CAPACITY];
    file_path(path, (const char *)directory, name);
    HANDLE file = open_file(path, GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING);
    if (file == INVALID_HANDLE_VALUE)
        return missing_file(GetLastError()) ? -2 : -1;
    DWORD count;
    BOOL read = ReadFile(file, output, (DWORD)capacity, &count, NULL);
    CloseHandle(file);
    return read ? (intptr_t)count : -1;
}

int tiny_store_replace(intptr_t directory, const char *name, const char *temporary,
                       const char *input, size_t length) {
    char path[PATH_CAPACITY], pending[PATH_CAPACITY];
    file_path(path, (const char *)directory, name);
    file_path(pending, (const char *)directory, temporary);
    if (!DeleteFileA(pending) && !missing_file(GetLastError()))
        return -1;
    HANDLE file = open_file(pending, GENERIC_WRITE, 0, CREATE_NEW);
    if (file == INVALID_HANDLE_VALUE)
        return -1;
    DWORD count;
    BOOL written = WriteFile(file, input, (DWORD)length, &count, NULL) &&
                   count == length && FlushFileBuffers(file);
    BOOL closed = CloseHandle(file);
    if (written && closed && MoveFileExA(pending, path, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH))
        return 0;
    DeleteFileA(pending);
    return -1;
}

int tiny_store_delete(intptr_t directory, const char *name) {
    char path[PATH_CAPACITY];
    file_path(path, (const char *)directory, name);
    if (DeleteFileA(path))
        return 1;
    return missing_file(GetLastError()) ? 0 : -1;
}

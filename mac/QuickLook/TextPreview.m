#import "TextPreview.h"
#include <errno.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

static NSMutableData *failure(NSError **error, int code) {
    if (error) *error = [NSError errorWithDomain:NSPOSIXErrorDomain code:code userInfo:nil];
    return nil;
}

// Read one extra byte to distinguish an exact fit from a clipped preview.
static NSMutableData *readPrefix(NSURL *url, NSError **error) {
    if (!url.isFileURL || !url.fileSystemRepresentation) return failure(error, EINVAL);
    int fd = open(url.fileSystemRepresentation, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK);
    if (fd < 0) return failure(error, errno);
    struct stat st;
    int status = fstat(fd, &st);
    if (status < 0 || !S_ISREG(st.st_mode)) {
        int code = status < 0 ? errno : EINVAL;
        close(fd);
        return failure(error, code);
    }

    NSUInteger capacity = (NSUInteger)MIN(st.st_size, NRRPreviewLimit + 1);
    NSMutableData *data = [NSMutableData dataWithLength:capacity];
    NSUInteger offset = 0;
    while (offset < capacity) {
        ssize_t count = read(fd, (uint8_t *)data.mutableBytes + offset, capacity - offset);
        if (count < 0 && errno == EINTR) continue;
        if (count < 0) {
            int code = errno;
            close(fd);
            return failure(error, code);
        }
        if (count == 0) break;
        offset += count;
    }
    close(fd);
    data.length = offset;
    return data;
}

NSData *NRRPreviewData(NSURL *url, NSError **error) {
    NSMutableData *prefix = readPrefix(url, error);
    if (!prefix) return nil;
    const uint8_t *bytes = prefix.bytes;
    BOOL clipped = prefix.length > NRRPreviewLimit;
    NSUInteger end = MIN(prefix.length, NRRPreviewLimit);
    NSUInteger start = 0;
    NSStringEncoding encoding = NSUTF8StringEncoding;

    if (end >= 4 && (!memcmp(bytes, "\xff\xfe\0\0", 4) || !memcmp(bytes, "\0\0\xfe\xff", 4))) {
        encoding = bytes[0] ? NSUTF32LittleEndianStringEncoding : NSUTF32BigEndianStringEncoding;
        start = 4;
    } else if (end >= 2 && (!memcmp(bytes, "\xff\xfe", 2) || !memcmp(bytes, "\xfe\xff", 2))) {
        BOOL little = bytes[0] == 0xff;
        encoding = little ? NSUTF16LittleEndianStringEncoding : NSUTF16BigEndianStringEncoding;
        start = 2;
        // An even boundary can still fall between the two halves of a surrogate pair.
        if (clipped && (bytes[end - (little ? 1 : 2)] & 0xfc) == 0xd8) end -= 2;
    } else {
        if (end >= 3 && !memcmp(bytes, "\xef\xbb\xbf", 3)) start = 3;
        if (end && memchr(bytes, 0, end)) return failure(error, EILSEQ);
        if (clipped) {
            while (end > NRRPreviewLimit - 3 && (bytes[end] & 0xc0) == 0x80) end--;
        }
    }

    if (end == start) return [@"(Empty file)" dataUsingEncoding:NSUTF8StringEncoding];
    NSString *text = [[NSString alloc] initWithBytes:bytes + start length:end - start encoding:encoding];
    NSString *notice = @"\n\n… Preview truncated. Open the file to read more.";
    if (text && encoding == NSUTF8StringEncoding) {
        // UTF-8 is already validated. Reuse the read buffer, including on large files.
        if (start) [prefix replaceBytesInRange:NSMakeRange(0, start) withBytes:NULL length:0];
        if (clipped) {
            prefix.length = end - start;
            [prefix appendData:[notice dataUsingEncoding:NSUTF8StringEncoding]];
        }
        return prefix;
    }
    if (!text && encoding == NSUTF8StringEncoding && start == 0) {
        // A Windows-1252 byte that looks like a UTF-8 continuation is still a full character.
        end = MIN(prefix.length, NRRPreviewLimit);
        text = [[NSString alloc] initWithBytes:bytes length:end encoding:NSWindowsCP1252StringEncoding];
    }
    if (!text || [text rangeOfString:@"\0"].location != NSNotFound) return failure(error, EILSEQ);
    if (clipped) text = [text stringByAppendingString:notice];
    return [text dataUsingEncoding:NSUTF8StringEncoding];
}

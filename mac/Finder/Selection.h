#import <Foundation/Foundation.h>

// A selection is transferred once. The URL carries only an opaque request ID.
NSURL *NRRPublishSelection(NSArray<NSURL *> *urls);
void NRRDiscardSelection(NSURL *request);
void nrr_take_selection(const char *request, void *context,
                        void (*receive)(void *context, const char *path));

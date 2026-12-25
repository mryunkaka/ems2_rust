import { cn } from 'cn';
import { CircleAlertIcon, FileIcon, PlusIcon, XIcon } from 'lucide-react';

import { Alert, AlertDescription, AlertTitle } from '@/components/reui/alert';
import { Button } from '@/components/ui/button';
import { formatBytes, useFileUpload, type FileMetadata, type FileWithPreview } from '@/hooks/use-file-upload';

interface FileUploadCompactProps {
    maxFiles?: number;
    maxSize?: number;
    accept?: string;
    multiple?: boolean;
    className?: string;
    buttonLabel?: string;
    emptyText?: string;
    onFilesChange?: (files: FileWithPreview[]) => void;
}

export function Pattern({
    maxFiles = 1,
    maxSize = 5 * 1024 * 1024, // 5MB
    accept = 'image/png,image/jpeg,image/jpg',
    multiple = false,
    className,
    buttonLabel = 'Pilih file',
    emptyText = 'PNG atau JPG (maks 1 file)',
    onFilesChange,
}: FileUploadCompactProps) {
    const [
        { files, isDragging, errors },
        { removeFile, handleDragEnter, handleDragLeave, handleDragOver, handleDrop, openFileDialog, getInputProps },
    ] = useFileUpload({
        maxFiles,
        maxSize,
        accept,
        multiple,
        onFilesChange,
    });

    const isImage = (file: File | FileMetadata) => {
        const type = file instanceof File ? file.type : file.type;
        return type.startsWith('image/');
    };

    return (
        <div className={cn('w-full', className)}>
            {/* Compact Upload Area */}
            <div
                className={cn(
                    'border-border flex min-w-0 flex-wrap items-center gap-3 rounded-lg border border-dashed p-3 transition-colors sm:flex-nowrap',
                    isDragging
                        ? 'border-primary bg-primary/5'
                        : 'border-muted-foreground/25 hover:border-muted-foreground/50',
                )}
                onDragEnter={handleDragEnter}
                onDragLeave={handleDragLeave}
                onDragOver={handleDragOver}
                onDrop={handleDrop}
            >
                <input {...getInputProps()} className="sr-only" />

                {/* Upload Button */}
                <Button
                    type="button"
                    onClick={openFileDialog}
                    size="sm"
                    variant="outline"
                    className={cn('shrink-0', isDragging && 'animate-bounce')}
                >
                    <PlusIcon className="h-4 w-4" />
                    {buttonLabel}
                </Button>

                {/* File Previews */}
                <div className="flex min-w-0 flex-1 items-center gap-2">
                    {files.length === 0 ? (
                        <p className="text-muted-foreground truncate text-xs">{emptyText}</p>
                    ) : (
                        files.map((fileItem) => (
                            <div key={fileItem.id} className="group/item relative flex min-w-0 items-center gap-2">
                                {isImage(fileItem.file) && fileItem.preview ? (
                                    <img
                                        src={fileItem.preview}
                                        alt={fileItem.file.name}
                                        className="h-10 w-10 shrink-0 rounded-md border object-cover"
                                        title={`${fileItem.file.name} (${formatBytes(fileItem.file.size)})`}
                                    />
                                ) : (
                                    <div
                                        className="bg-muted flex h-10 w-10 shrink-0 items-center justify-center rounded-md border"
                                        title={`${fileItem.file.name} (${formatBytes(fileItem.file.size)})`}
                                    >
                                        <FileIcon className="text-muted-foreground h-4 w-4" />
                                    </div>
                                )}

                                <span className="text-foreground truncate text-xs font-medium">
                                    {fileItem.file.name}
                                </span>

                                {/* Remove Button */}
                                <Button
                                    type="button"
                                    onClick={() => removeFile(fileItem.id)}
                                    variant="outline"
                                    size="icon"
                                    aria-label="Hapus file"
                                    className="ms-auto size-6 shrink-0 rounded-full"
                                >
                                    <XIcon className="size-3" />
                                </Button>
                            </div>
                        ))
                    )}
                </div>

                {/* File Count */}
                {files.length > 0 && (
                    <div className="text-muted-foreground shrink-0 text-xs">
                        {files.length}/{maxFiles}
                    </div>
                )}
            </div>

            {/* Error Messages */}
            {errors.length > 0 && (
                <Alert variant="destructive" className="mt-2">
                    <CircleAlertIcon />
                    <AlertTitle>File upload error</AlertTitle>
                    <AlertDescription>
                        {errors.map((error, index) => (
                            <p key={index} className="last:mb-0">
                                {error}
                            </p>
                        ))}
                    </AlertDescription>
                </Alert>
            )}
        </div>
    );
}

export { Pattern as FileUploadCompact };

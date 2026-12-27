/* Linux i386 ELF, synthetic guest only. No retail code or assets. */
.section .text
.code32
.global _start
_start:
    mov %esp, %ebp
    push $19
    push $23
    call *import_slot
    cmp $42, %eax
    jne fail
    cmp %ebp, %esp
    jne fail
    /* Exercise native x87 and a guest-style memory operand. */
    fildl operand
    fiaddl operand
    fistpl result
    cmpl $42, result
    jne fail
    xor %ebx, %ebx
    jmp exit
fail:
    mov $1, %ebx
exit:
    mov $1, %eax
    int $0x80
/* stdcall: two 32-bit arguments, callee cleanup. */
provider:
    mov 4(%esp), %eax
    add 8(%esp), %eax
    ret $8
.section .data
.align 4
import_slot: .long provider
operand: .long 21
result: .long 0
.section .note.GNU-stack,"",@progbits

//! Shared by completion and the lightweight highlighters.
pub(in crate::editor) fn words(id: &str) -> &'static str {
    match id {
        "asn1" => {
            "BEGIN END DEFINITIONS EXPLICIT IMPLICIT TAGS AUTOMATIC IMPORTS EXPORTS FROM OPTIONAL DEFAULT OBJECT IDENTIFIER INTEGER STRING OCTET UTF8String PrintableString BOOLEAN SEQUENCE CHOICE ENUMERATED SET OF BIT SIZE TRUE FALSE MODULE-IDENTITY OBJECT-TYPE SYNTAX ACCESS MAX-ACCESS STATUS DESCRIPTION INDEX"
        }
        "avs" => {
            "function return global try catch assert eval Import LoadPlugin AviSource DirectShowSource BlankClip ColorBars ImageSource Subtitle Trim Crop AddBorders LanczosResize BicubicResize ConvertToYV12 ConvertToRGB AudioDub AssumeFPS last"
        }
        "baanc" => {
            "declaration functions function domain table field extern long double string select selectdo selectempty selecterror endselect from where order by group as for update if then else endif endfor while endwhile return ref void before.program after.program before.display after.field"
        }
        "blitzbasic" => {
            "Function EndFunction End Return Local Global Const Dim If Then Else ElseIf EndIf Select Case Default For To Step Next Repeat Until Forever While Wend Type Field New Each Delete Include Graphics Graphics3D SetBuffer Flip Cls Print Text Locate Color CreateCamera CreateCube RenderWorld"
        }
        "csound" => {
            "instr endin opcode endop xin xout init out outs prints oscil oscili poscil linen linseg diskin2 reverb balance chnget chnset schedule if then else endif while do od goto kgoto sr ksmps nchnls"
        }
        "escript" => {
            "program endprogram function endfunction export use include var const global local declare enum endenum struct array dictionary if then elseif else endif case endcase while endwhile for to endfor foreach in endforeach repeat until return break continue"
        }
        "forth" => {
            "DUP DROP SWAP OVER ROT PICK NIP TUCK DEPTH EMIT CR TYPE SPACE SPACES IF ELSE THEN BEGIN WHILE REPEAT AGAIN UNTIL DO LOOP LEAVE EXIT CASE OF ENDOF ENDCASE CONSTANT VARIABLE CREATE ALLOT DOES IMMEDIATE RECURSE POSTPONE INCLUDE DECIMAL HEX CELLS"
        }
        "freebasic" => {
            "Dim As Integer Long Double Single String UByte UInteger Boolean Ptr ByVal ByRef Sub Function Declare Scope End Return Type Enum Namespace Shared Const Static If Then ElseIf Else Select Case For To Step Next Do Loop Until While Wend Print Input Open Close Using Option Explicit"
        }
        "gui4cli" => {
            "G4C G4CU WINDOW NEWFILE TEXTFILE XBUTTON XTEXT XINPUT XCHECKBOX XLISTVIEW XSLIDER XIMAGE XGROUP XMENU XFONT XONLOAD XONCLOSE XROUTINE XKEY IF ELSE ENDIF GOTO RETURN SET PRINT RUN"
        }
        "hollywood" => {
            "Function EndFunction Local Global Const Dim If Then Else ElseIf EndIf Switch Case Default EndSwitch For To Next Step While Wend Repeat Until Break Return Block EndBlock DisplayBrush LoadBrush SetFont TextOut WaitEvent EscapeQuit CreateDisplay"
        }
        "kix" => {
            "Break Call Case Cd Cls Color Copy Del Dim Display Do Until Else EndIf Exit For Each In To Next Function EndFunction Global If Loop Quit Return Select EndSelect Shell Sleep Use While And Or Not"
        }
        "mssql" => {
            "SELECT FROM WHERE INSERT INTO VALUES UPDATE SET DELETE JOIN LEFT RIGHT INNER OUTER CROSS APPLY ON ORDER GROUP BY LIMIT OFFSET ASC DESC HAVING AS AND OR NOT NULL DISTINCT COUNT CREATE TABLE DROP ALTER INDEX PRIMARY KEY BEGIN END IF ELSE WHILE RETURN DECLARE EXEC EXECUTE PRINT GO TOP WITH NOLOCK MERGE OUTPUT TRANSACTION COMMIT ROLLBACK PROCEDURE PROC VIEW TRIGGER DATABASE USE CURSOR FETCH THROW TRY CATCH NVARCHAR VARCHAR INT BIT DATETIME IDENTITY ISNULL GETDATE"
        }
        "mmixal" => {
            "LOC GREG IS BYTE WYDE TETRA OCTA PREFIX BSPEC ESPEC SET SETL SETML SETMH SETH INCL ADD ADDU SUB SUBU MUL DIV NEG CMP CMPU LDA LDB LDW LDT LDO STB STW STT STO JMP GO PUSHJ POP TRAP TRIP RESUME GET PUT BN BZ BP BNZ OR AND XOR SWYM"
        }
        "nncrontab" => {
            "Action Time Rule Task WatchDir WatchFile WatchWinCreate WatchProcStart Days Months Year WeekDay RunOnce RunMissed AsLoggedUser LoadProfile ShowNormal ShowMinimized StartIn Priority IF THEN ELSE DO LOOP BEGIN UNTIL TRUE FALSE"
        }
        "oscript" => {
            "function end if then else elseif for to downto in by while repeat until switch case default return break breakif continue continueif public private protected inherit object Integer String Boolean Dynamic Assoc Date List Record Long Real Void"
        }
        "postscript" => {
            "def bind dict begin end save restore gsave grestore showpage moveto rmoveto lineto rlineto curveto arc closepath newpath fill eofill stroke setlinewidth setrgbcolor setgray translate rotate scale findfont scalefont setfont show stringwidth dup exch pop add sub mul div if ifelse for repeat"
        }
        "purebasic" => {
            "Procedure ProcedureReturn EndProcedure Declare DeclareModule EndDeclareModule Module EndModule Structure EndStructure Define Protected Global Static NewList NewMap Dim If Else ElseIf EndIf For To Step Next While Wend Repeat Until Select Case Default EndSelect Debug OpenWindow WaitWindowEvent Enumeration EndEnumeration IncludeFile"
        }
        "raku" => {
            "unit module class role grammar method sub submethod multi proto token rule regex enum subset has is does my our state constant use need require given when default if elsif else unless for loop while until return say print gather take start await react whenever supply try CATCH BEGIN END Nil True False Str Int Num Bool Array Hash"
        }
        "rebol" => {
            "REBOL func function does has make object context use set get if either unless while until loop repeat foreach for forall switch case reduce compose bind print probe append insert remove copy first last next tail head read write load save return exit break true false none"
        }
        "rc" => {
            "BEGIN END DIALOG DIALOGEX MENU MENUEX MENUITEM POPUP SEPARATOR STRINGTABLE VERSIONINFO BLOCK VALUE FILEVERSION PRODUCTVERSION STYLE EXSTYLE CAPTION FONT CLASS LANGUAGE CONTROL DEFPUSHBUTTON PUSHBUTTON LTEXT RTEXT CTEXT EDITTEXT CHECKBOX GROUPBOX COMBOBOX LISTBOX ICON BITMAP CURSOR RCDATA ACCELERATORS"
        }
        "sas" => {
            "DATA SET RUN QUIT PROC SQL PRINT SORT MEANS FREQ REPORT IMPORT EXPORT CONTENTS FORMAT INFORMAT INPUT PUT OUTPUT CARDS DATALINES LIBNAME OPTIONS TITLE FOOTNOTE KEEP DROP LENGTH LABEL BY WHERE MERGE RETAIN ARRAY IF THEN ELSE DO TO END SELECT FROM GROUP ORDER AS CLASS VAR"
        }
        "scheme" => {
            "define define-syntax syntax-rules lambda let letrec begin set if cond else case and or when unless do delay quote quasiquote unquote import export library include display write newline list cons car cdr map apply call-with-values values vector"
        }
        "smalltalk" => {
            "self super nil true false thisContext subclass new initialize yourself size class printString value return"
        }
        "spice" => {
            "DC AC SIN PULSE PWL EXP SFFM POLY VALUE TABLE PARAMS NMOS PMOS NPN PNP D SW AREA TC LEVEL IS BF VTO"
        }
        "stx" => {
            "PROGRAM END_PROGRAM FUNCTION END_FUNCTION FUNCTION_BLOCK END_FUNCTION_BLOCK TYPE END_TYPE STRUCT END_STRUCT VAR VAR_INPUT VAR_OUTPUT VAR_IN_OUT VAR_GLOBAL VAR_TEMP VAR_EXTERNAL END_VAR CONSTANT RETAIN IF THEN ELSE ELSIF END_IF CASE OF END_CASE FOR TO BY DO END_FOR WHILE END_WHILE REPEAT UNTIL END_REPEAT RETURN EXIT AND OR XOR NOT MOD BOOL INT DINT REAL WORD BYTE TIME STRING ARRAY TRUE FALSE"
        }
        "visualprolog" => {
            "goal namespace interface class implement inherits supports open domains predicates clauses constructors facts properties constants end if then else elseif foreach do try catch finally in and or not true fail procedure determ nondeterm integer string symbol real"
        }
        "f77" => {
            "PROGRAM SUBROUTINE FUNCTION INTEGER CHARACTER DOUBLE PRECISION DIMENSION COMMON CONTINUE FORMAT PRINT WRITE READ STOP END"
        }
        "f90" => {
            "program module implicit none contains subroutine function integer character real logical use type intent end"
        }
        _ => "",
    }
}
